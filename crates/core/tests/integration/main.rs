//! Every integration test of the core, in one binary: each file here is a module of it.
//!
//! One binary and not one for each file, for the time the tests take, above all on CI's Macs.
//! Each test binary is compiled and linked with all it uses on its own: 39 of them were half of
//! what a build of the workspace compiled. And `cargo test` runs one binary after another, each
//! waiting for its slowest test, where one binary runs every test in one pool, as many at a time
//! as there are cores.
//!
//! So a new file goes in here, as a module below, and takes the shared fixtures from
//! `crate::common`, in its last group of imports. One put beside this folder would be made a
//! binary of its own. One file's tests run with `cargo test -p swarmed-core --test integration
//! <file>::`.

mod common;
mod sources;

mod accounts;
mod acp;
mod action_runs;
mod agent_browser;
mod agent_devices;
mod agent_setup;
mod agent_upkeep;
mod apps;
mod asks_by_id;
mod bare_words;
mod beside;
mod browser;
mod browser_sites;
mod builtin_mcp;
mod chats;
mod checkpoints;
mod cleanup;
mod close_workers;
mod cloud;
mod commands;
mod compacting;
mod continuation;
mod dead_agent;
mod deciding;
mod device_pane;
mod devices;
mod devices_ios;
mod elsewhere;
mod export;
mod find;
mod following;
mod from_device;
mod github_mentions;
mod go_on;
mod groups;
mod guides;
mod helpers;
mod inbox;
mod issues;
mod keep_awake;
mod links;
mod mcp_servers;
mod memories;
mod mentions;
mod merging;
mod models;
mod notices;
mod one_call;
mod outside;
mod own_tools;
mod pairing;
mod parents;
mod pasted;
mod peer_tasks;
mod peers;
mod phone_app;
mod phone_pairing;
mod phone_push;
mod phone_settings;
mod pick;
mod pinned;
mod project_secrets;
mod publish_hooks;
mod put_away;
mod remote;
mod repo_servers;
mod returned;
mod reviews;
mod rewind;
mod roles;
mod schedules;
mod sessions;
mod setups;
mod short_texts;
mod side;
mod skills;
mod snooze;
mod switching;
mod tasks;
mod versions;
mod watches;
mod while_updating;
mod whole_files;
