package dev.kauneckas.swarmed.share;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;

/**
 * Another app on the phone that has images to share: the tests' own, which Android runs in a process and
 * under a user id of its own. OthersOnAndroid.kt is how a test reaches it.
 *
 * <p>It is no Kotlin, whose library is only in the app's APK, and so not in this process.
 */
public final class OthersProvider extends ContentProvider {
    /** What a test handed over, to be given to whoever asks. */
    private ParcelFileDescriptor handed;

    /** The ends of pipes that nothing is written into. As long as they are open, no reader is at an end. */
    private final List<ParcelFileDescriptor> silent = new CopyOnWriteArrayList<>();

    @Override
    public boolean onCreate() {
        return true;
    }

    /** What is at an address goes by the first word of its path, and the last one names a file. */
    @Override
    public ParcelFileDescriptor openFile(Uri address, String mode) throws FileNotFoundException {
        File file = new File(getContext().getCacheDir(), address.getLastPathSegment());
        switch (address.getPathSegments().get(0)) {
            case "whole":
                return ParcelFileDescriptor.open(file, ParcelFileDescriptor.parseMode(mode));
            case "half":
                return openPipeHelper(address, "image/jpeg", null, file, OthersProvider::writesHalf);
            case "endless":
                return openPipeHelper(address, "image/jpeg", null, file, OthersProvider::writesOn);
            case "silent":
                return opensSilent();
            case "ends":
                // Whoever asks gets no answer, and Android tells them that nobody is there any more.
                Process.killProcess(Process.myPid());
                throw new FileNotFoundException();
            case "handed":
                return handed;
            default:
                throw new FileNotFoundException();
        }
    }

    private ParcelFileDescriptor opensSilent() throws FileNotFoundException {
        try {
            ParcelFileDescriptor[] ends = ParcelFileDescriptor.createPipe();
            silent.add(ends[1]);
            return ends[0];
        } catch (IOException none) {
            throw new FileNotFoundException();
        }
    }

    /** Takes over what openFile gives for "handed". */
    @Override
    public Bundle call(String method, String word, Bundle with) {
        handed = with.getParcelable(method);
        return null;
    }

    private static void writesHalf(
            ParcelFileDescriptor to, Uri address, String type, Bundle options, File file) {
        try (FileOutputStream out = new FileOutputStream(to.getFileDescriptor())) {
            byte[] whole = bytesOf(file);
            out.write(Arrays.copyOf(whole, whole.length / 2));
        } catch (IOException gone) {
            // Whoever read it has stopped.
        }
    }

    /** A little at a time, until nobody reads it any more. */
    private static void writesOn(
            ParcelFileDescriptor to, Uri address, String type, Bundle options, File file) {
        try (FileOutputStream out = new FileOutputStream(to.getFileDescriptor())) {
            while (true) {
                out.write(0);
                Thread.sleep(20);
            }
        } catch (IOException | InterruptedException over) {
            // Whoever read it has stopped.
        }
    }

    private static byte[] bytesOf(File file) throws IOException {
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        byte[] some = new byte[8192];
        try (FileInputStream in = new FileInputStream(file)) {
            for (int size = in.read(some); size >= 0; size = in.read(some)) {
                all.write(some, 0, size);
            }
        }
        return all.toByteArray();
    }

    @Override
    public String getType(Uri address) {
        return "image/jpeg";
    }

    @Override
    public Cursor query(Uri address, String[] what, String which, String[] with, String order) {
        return null;
    }

    @Override
    public Uri insert(Uri address, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri address, String which, String[] with) {
        File[] files = getContext().getCacheDir().listFiles();
        int gone = 0;
        for (File file : files == null ? new File[0] : files) {
            gone += file.delete() ? 1 : 0;
        }
        return gone;
    }

    @Override
    public int update(Uri address, ContentValues values, String which, String[] with) {
        return 0;
    }
}
