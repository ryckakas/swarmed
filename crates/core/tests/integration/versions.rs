//! A file a task changed, as it was where the task's branch started and as it is in its
//! worktree: images as `data:` addresses, text as text, anything else said by what it is, and
//! nothing read or opened out of the worktree.

use std::path::Path;

use swarmed_core::{
    Core, Error, FileVersion, MAX_IMAGE_MB, NewTaskOptions, Task, VersionSide, hooks,
};

use crate::common::{Fixture, core_with_project, fixture, git};

const OLD_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR as it was";
const NEW_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR as it is now, larger";
const SVG: &str = "<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n";

/// The size over which nothing is read.
const TOO_LARGE: u64 = (MAX_IMAGE_MB * 1024 * 1024 + 1) as u64;

fn write(dir: &Path, path: &str, bytes: &[u8]) {
    let file = dir.join(path);
    std::fs::create_dir_all(file.parent().expect("in a folder")).expect("test setup");
    std::fs::write(file, bytes).expect("test setup");
}

/// A core with task `one`, whose branch starts from a commit holding `committed`.
async fn task_from(fx: &Fixture, committed: &[(&str, &[u8])]) -> (Core, Task) {
    for (path, bytes) in committed {
        write(&fx.repo, path, bytes);
    }
    git(&fx.repo, &["add", "."]);
    git(&fx.repo, &["commit", "--quiet", "-m", "files"]);
    let core = core_with_project(fx).await;
    let task = core
        .task_new("demo", "one", NewTaskOptions::default(), &hooks::discard)
        .await
        .expect("test setup");
    (core, task)
}

async fn version(core: &Core, path: &str, side: VersionSide) -> FileVersion {
    core.task_change_version("demo", "one", path, side)
        .await
        .expect("reads")
}

/// The address and size of an image version, which it has to be.
fn image(version: &FileVersion) -> (&str, u64) {
    match version {
        FileVersion::Image { address, bytes } => (address, *bytes),
        other => panic!("not an image: {other:?}"),
    }
}

fn other(what: &str, bytes: u64, opens: bool) -> FileVersion {
    FileVersion::Other {
        what: what.to_string(),
        bytes,
        opens,
    }
}

#[tokio::test]
async fn an_image_is_read_as_it_was_and_as_it_is() {
    let fx = fixture();
    let committed: [(&str, &[u8]); 3] = [
        ("public/logo.png", OLD_PNG),
        ("gone.txt", b"bye\n"),
        ("art/b.png", OLD_PNG),
    ];
    let (core, task) = task_from(&fx, &committed).await;
    let worktree = &task.worktree_path;
    write(worktree, "public/logo.png", NEW_PNG);
    write(worktree, "public/icon.svg", SVG.as_bytes());
    std::fs::remove_file(worktree.join("gone.txt")).expect("deletes");
    // A folder deleted, and a file of its name in its place.
    std::fs::remove_dir_all(worktree.join("art")).expect("deletes");
    write(worktree, "art", b"now a file\n");

    let old = version(&core, "public/logo.png", VersionSide::Old).await;
    let new = version(&core, "public/logo.png", VersionSide::New).await;
    for (shown, bytes) in [(&old, OLD_PNG), (&new, NEW_PNG)] {
        let (address, size) = image(shown);
        assert!(address.starts_with("data:image/png;base64,"), "{address}");
        assert_eq!(size, bytes.len() as u64);
        assert_eq!(shown.image_bytes().as_deref(), Some(bytes));
    }
    assert_ne!(old, new);

    // An added file was not there; an SVG is an image of its own type.
    assert_eq!(
        version(&core, "public/icon.svg", VersionSide::Old).await,
        FileVersion::Absent
    );
    let svg = version(&core, "public/icon.svg", VersionSide::New).await;
    let FileVersion::Image { address, .. } = &svg else {
        panic!("not an image: {svg:?}");
    };
    assert!(
        address.starts_with("data:image/svg+xml;base64,"),
        "{address}"
    );
    assert_eq!(svg.image_bytes().as_deref(), Some(SVG.as_bytes()));

    // A deleted file is there no more; text comes as text.
    let text = FileVersion::Text {
        text: "bye\n".to_string(),
        truncated: false,
        bytes: 4,
        opens: false,
    };
    assert_eq!(version(&core, "gone.txt", VersionSide::Old).await, text);
    assert_eq!(
        version(&core, "gone.txt", VersionSide::New).await,
        FileVersion::Absent
    );
    let in_a_folder_gone = version(&core, "art/b.png", VersionSide::Old).await;
    assert_eq!(image(&in_a_folder_gone).1, OLD_PNG.len() as u64);
    assert_eq!(
        version(&core, "art/b.png", VersionSide::New).await,
        FileVersion::Absent
    );
}

#[tokio::test]
async fn what_is_no_image_shown_is_said_and_nothing_too_large_is_read() {
    let fx = fixture();
    let committed = vec![0; usize::try_from(TOO_LARGE).expect("fits")];
    let (core, task) = task_from(&fx, &[("big.bin", &committed)]).await;
    let worktree = &task.worktree_path;
    write(worktree, "scan.tiff", b"II*\0 the rest of a TIFF");
    write(worktree, "docs/report.pdf", b"%PDF-1.7\n\0\x01 the rest");
    // Sparse files: reading one would take its whole size in memory.
    for sparse in ["huge.bin", "poster.png"] {
        let huge = std::fs::File::create(worktree.join(sparse)).expect("creates");
        huge.set_len(TOO_LARGE).expect("grows");
    }

    // An image or a PDF by its name opens in the system's viewer; anything else does not.
    assert_eq!(
        version(&core, "scan.tiff", VersionSide::New).await,
        other("a TIFF image", 23, true)
    );
    assert_eq!(
        version(&core, "docs/report.pdf", VersionSide::New).await,
        other("a binary file", 20, true)
    );
    let too_large = format!("a file over {MAX_IMAGE_MB} MB");
    assert_eq!(
        version(&core, "huge.bin", VersionSide::New).await,
        other(&too_large, TOO_LARGE, false)
    );
    assert_eq!(
        version(&core, "poster.png", VersionSide::New).await,
        other(&too_large, TOO_LARGE, true)
    );
    assert_eq!(
        version(&core, "big.bin", VersionSide::Old).await,
        other(&too_large, TOO_LARGE, false)
    );
}

#[cfg(unix)]
#[tokio::test]
async fn a_path_out_of_the_worktree_is_neither_read_nor_opened() {
    let fx = fixture();
    let (core, task) = task_from(&fx, &[("public/logo.png", OLD_PNG)]).await;
    let worktree = &task.worktree_path;
    let elsewhere = fx.repo.parent().expect("in a folder").join("elsewhere");
    let secret = elsewhere.join("secret.png");
    write(&elsewhere, "secret.png", NEW_PNG);
    let link = |to: &Path, name: &str| {
        std::os::unix::fs::symlink(to, worktree.join(name)).expect("links");
    };
    link(&secret, "outside.png");
    link(&elsewhere, "elsewhere");
    link(&worktree.join("not-there.png"), "dangling.png");
    write(worktree, "notes.txt", b"text\n");

    for side in [VersionSide::Old, VersionSide::New] {
        let read = core.task_change_version("demo", "one", "../demo/README.md", side);
        assert!(
            matches!(read.await, Err(Error::PathOutsideWorktree(_))),
            "{side:?}"
        );
        let opened = core.task_change_open("demo", "one", "../secret.png", side);
        assert!(
            matches!(opened.await, Err(Error::PathOutsideWorktree(_))),
            "{side:?}"
        );
    }
    // A link is said to be one, as git sees it, never followed or opened, wherever it leads.
    let leads_out = secret.as_os_str().len() as u64;
    assert_eq!(
        version(&core, "outside.png", VersionSide::New).await,
        other("a link", leads_out, false)
    );
    let dangling = version(&core, "dangling.png", VersionSide::New).await;
    assert!(
        matches!(dangling, FileVersion::Other { ref what, opens: false, .. } if what == "a link")
    );
    for path in ["outside.png", "dangling.png"] {
        let opened = core.task_change_open("demo", "one", path, VersionSide::New);
        assert!(
            matches!(opened.await, Err(Error::OpenFailed { .. })),
            "{path}"
        );
    }
    // A folder on the way that leads out of the worktree is refused, to read or to open.
    let through = "elsewhere/secret.png";
    let read = core.task_change_version("demo", "one", through, VersionSide::New);
    assert!(matches!(read.await, Err(Error::PathOutsideWorktree(_))));
    let opened = core.task_change_open("demo", "one", through, VersionSide::New);
    assert!(matches!(opened.await, Err(Error::PathOutsideWorktree(_))));
    // Nothing is opened that is not there, nor anything but an image or a PDF.
    let opened = core.task_change_open("demo", "one", "outside.png", VersionSide::Old);
    assert!(matches!(opened.await, Err(Error::OpenFailed { .. })));
    for side in [VersionSide::Old, VersionSide::New] {
        let opened = core.task_change_open("demo", "one", "notes.txt", side);
        assert!(
            matches!(opened.await, Err(Error::OpenFailed { .. })),
            "{side:?}"
        );
    }
}
