# Kofi Launcher

Kofi is a desktop launcher for Minecraft Java Edition. It is built with Rust and Slint.

## Goal

Kofi aims to make Minecraft easy for beginners. The main target is easy mod downloading: find a mod, install it, and play, with as few steps as possible. The interface must stay simple and clear for new players.

## Current stage

Kofi is an early work in progress. Today it has:

- A desktop window with two tabs: Home and Settings.
- A Home tab with example instance cards (name, version, loader). The cards are not connected to real game folders yet.
- A Settings tab with placeholder text.
- Microsoft sign-in with a local redirect and PKCE. No client secret is used.
- The Minecraft skin head in the top-left corner after sign-in. Click it to sign out.

Sign-in loads the Xbox Live, XSTS, and Minecraft tokens. The last step, Minecraft login, needs Mojang's approval for the app's client ID. Until Mojang approves the app, sign-in stops with an error.

Not built yet: launching the game, real instance management, mod downloading, and saving the account between runs.

## Requirements

- Rust toolchain (edition 2024).
- Linux with a graphical desktop (Kofi uses the Slint desktop backend).

## Build and run

```sh
cargo run
```

