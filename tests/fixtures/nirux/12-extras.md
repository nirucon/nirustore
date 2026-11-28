# Extras

Extras are optional NIRU applications with their own repositories and release cadence. This chapter explains how to install, update and remove them with `nirux extras`, then gives a short practical tour of each one, and ends with the small core tools NIRUWEBAPP, NIRUFETCH and NIRUSHARE.

## How extras work

All extras are native programs drawn directly on X11, like the core suite: NIRUNOTE, NIRUPRES and NIRUFLOW are no longer Python and Qt, NPLAY is no longer Python, and NIRUAMP, NIRUSEC, NIRUGAME and NIRUDICTATE no longer use a GPU toolkit. They open in a few hundredths of a second and use about 8 to 20 MB. Updating an extra from an older version replaces the old install and keeps your files and settings.

A normal `nirux install` or `nirux update` never installs an extra. You ask for each one by name. Every NIRUX release pins one version of each extra, together with the SHA-256 of its source archive.

| Extra | Pinned | What it is | Status |
|---|---|---|---|
| [nirunote](#nirunote-markdown-editor) | 1.0.0 | Minimal Markdown editor and viewer | beta |
| [nirupres](#nirupres-presentations) | 3.1.0 | Presentation studio | beta |
| [nplay](#nplay-terminal-music-player) | 2.0.2 | Terminal music, radio and podcast player; also fully standalone | beta |
| [niruamp](#niruamp-graphical-frontend-for-nplay) | 0.7.1 | Graphical frontend for NPLAY with three retro skins (Classic, Phosphor, Hi-Fi Deck) and a levelled spectrum (requires NPLAY) | alpha |
| [niruflow](#niruflow-maintenance-and-cleanup) | 1.0.0 | Local maintenance and automation | alpha |
| [nirusec](#nirusec-firewall-and-security-overview) | 0.3.2 | Firewall, ports, updates, firmware and security overview | alpha |
| [nirugame](#nirugame-game-launcher) | 0.3.0 | Steam games, ROMs from your folders and RetroArch, and native games, with box art and optional SID music | alpha |
| [niruremote](#niruremote-remote-desktop) | 0.2.0 | Graphical remote desktop over Tailscale and SSH | alpha |
| [nirudictate](#nirudictate-local-dictation) | 0.4.0 | Local speech-to-text dictation, voice commands, and voice messages to opencode | alpha |
| [docker-stacks](#docker-stacks-docker-in-the-terminal) | 1.0.1 | Docker Compose stacks, containers, images, volumes and networks in the terminal | beta |
| [niruprodrive](#niruprodrive-proton-drive-backup-and-sharing) | 0.1.6 | Proton Drive backups per computer, sending, fetching and links, with a tray cloud | alpha |
| [nirutoday](#nirutoday-today-at-a-glance) | 0.1.1 | Today at a glance in a teletext look: SMHI weather, Sveriges Radio news, VMA, electricity price, name day and calendar | alpha |
| [nirusid](#nirusid-sid-music-player) | 0.1.1 | SID music player with HVSC lengths and STIL, raster bars and a chip view; the default player for .sid files | alpha |
| [nirusys](#nirusys-system-monitor) | 0.1.0 | Retro system monitor: CPU, memory, disks, network, GPU, sensors, battery, processes and system panels with phosphor graphs, 24-hour history and alerts; full window, desktop widget or mini strip | alpha |
| [nirusettings](#nirusettings-settings) | 0.2.1 | The NIRUX settings in one retro window: theme, window manager, bar, lock screen, screensaver, sounds, key bindings, extras and updates, checked before they are written | alpha |
| [nirux-thegame](#nirux-the-game) | 0.3.0 | NIRUX, the game: an original C64-style shooter in eight sectors, starring the silent guardian NIRUX, with SID-style music, three play modes, gamepad support and crisp scaling on any screen | alpha |
| [nirux-ii](#nirux-ii-night-of-the-daemons) | 0.2.0 | NIRUX II - Night of the Daemons: the second NIRUX game, a gothic C64-style action platformer in seven stages where NIRUX follows NULL into the Undercroft | alpha |
| [nirux-audio](#nirux-audio-audio-plugins) | 0.5.0 | NIRUX AUDIO: seventeen audio plugins for REAPER and every Linux DAW (CLAP, VST3, LV2) with the NIRUX look: tape, reverb, convolution, delay, EQ, modulation, vocal chain, pitch correction, NAM amp modeler, gate, mastering, mix assistant, dark effects, a synthesizer, a sampler, a drum machine and a tuner | alpha |
