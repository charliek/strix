# Installation

strix publishes prebuilt binaries for macOS and Linux (`amd64` and `arm64`) on
every release. **Homebrew** is the recommended path on macOS, **apt** on
Debian/Ubuntu, and the **stridelabs pacman repository** on Omarchy and Arch
Linux. Building from source is fully supported too.

## macOS (Homebrew)

```bash
brew install charliek/tap/strix
```

Upgrade later with:

```bash
brew update && brew upgrade strix
```

## Linux (apt)

Add the signed apt repository once, then install:

```bash
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://apt.stridelabs.ai/pubkey.gpg | \
  sudo tee /etc/apt/keyrings/apt-charliek.gpg > /dev/null
echo 'deb [signed-by=/etc/apt/keyrings/apt-charliek.gpg] https://apt.stridelabs.ai noble main' | \
  sudo tee /etc/apt/sources.list.d/apt-charliek.list
sudo apt update
sudo apt install strix
```

After that, `sudo apt update && sudo apt upgrade` picks up new releases. Tested on
Ubuntu 24.04+ and Pop!_OS 24.04; architectures `amd64` and `arm64`.

## Omarchy and Arch Linux (pacman)

strix is published to the signed `stridelabs` pacman repository at
`pkgs.stridelabs.ai` for `x86_64` and `aarch64`. The package depends on `git`, so
pacman installs it if it's missing.

Add the repository once. This step is the same on Omarchy and plain Arch:

```bash
curl -fsSL https://pkgs.stridelabs.ai/pubkey.asc | sudo pacman-key --add -
FPR=$(curl -fsSL https://pkgs.stridelabs.ai/pubkey.asc | gpg --show-keys --with-colons | awk -F: '/^fpr:/ { print $10; exit }')
sudo pacman-key --lsign-key "$FPR"
printf '[stridelabs]\nServer = https://pkgs.stridelabs.ai/arch/$arch\n' | \
  sudo tee /etc/pacman.d/stridelabs.conf >/dev/null
grep -qxF 'Include = /etc/pacman.d/stridelabs.conf' /etc/pacman.conf || \
  printf '\nInclude = /etc/pacman.d/stridelabs.conf\n' | sudo tee -a /etc/pacman.conf >/dev/null
```

`pacman-key --lsign-key` trusts the repository's key on this machine only. The
repository section lives in its own file, `/etc/pacman.d/stridelabs.conf`, and
`pacman.conf` gets a single `Include` line, so running the block again changes
nothing. The block doesn't sync anything. Each install path below syncs with a
full system upgrade, because Arch doesn't support refreshing the package list
(`-Sy`) and then installing on top of packages that weren't upgraded.

### Install on Omarchy

```bash
omarchy update && omarchy pkg add strix
```

`omarchy update` picks up the new repository and upgrades the system. Use it
rather than `pacman -Syu`: Omarchy blocks a direct `pacman -Syu` that would
upgrade packages. Answer yes when it asks to continue. Cancelling still exits
successfully, so the `&&` doesn't stop `omarchy pkg add`, which installs without
syncing. It fails with `target not found` on a first setup, but if an earlier
sync cached the stridelabs database it installs from that without the system
upgrade. If you cancelled, run `omarchy update` again. Later `omarchy update`
runs keep strix current along with everything else.

**Keep the repository across channel changes.** Switching Omarchy channels, or
running `omarchy refresh pacman`, replaces `/etc/pacman.conf` with Omarchy's
template. That drops the `Include` line, and strix stops getting updates without
any error. Omarchy runs `pre-refresh-pacman` hooks right after it rewrites the
file, so add one that puts the line back:

```bash
mkdir -p ~/.config/omarchy/hooks/pre-refresh-pacman.d
printf '%s\n' \
  '#!/bin/bash' \
  '# Re-add the stridelabs repository after Omarchy rewrites /etc/pacman.conf.' \
  "LINE='Include = /etc/pacman.d/stridelabs.conf'" \
  '[[ -r /etc/pacman.d/stridelabs.conf ]] || exit 0' \
  'grep -qxF "$LINE" /etc/pacman.conf || printf "\n%s\n" "$LINE" | sudo tee -a /etc/pacman.conf >/dev/null' \
  > ~/.config/omarchy/hooks/pre-refresh-pacman.d/stridelabs
```

Omarchy clears its cached `sudo` credentials before running hooks, so the hook
asks for your password when it re-adds the line. Without the hook, run the
`grep … || printf …` lines from the setup block again after every channel change.

### Install on Arch Linux

```bash
sudo pacman -Syu strix
```

This syncs the new repository, upgrades the system and installs strix in one
transaction. Later `sudo pacman -Syu` runs pick up new releases.

## Linux (`.deb`, no apt repo)

Prefer a one-off download over adding the repository? Grab the `.deb` for your
architecture from the [latest release](https://github.com/charliek/strix/releases/latest):

```bash
ARCH=$(dpkg --print-architecture)        # amd64 or arm64
VERSION=0.1.1                            # latest from the releases page
curl -fLO "https://github.com/charliek/strix/releases/download/v${VERSION}/strix_${VERSION}_${ARCH}.deb"
sudo apt install -y "./strix_${VERSION}_${ARCH}.deb"
```

## Build from source

strix is written in Rust and pins its toolchain in `rust-toolchain.toml`
(currently **1.97.1**). With [`mise`](https://mise.jdx.dev/) or `rustup`, the
correct toolchain installs automatically.

```bash
git clone https://github.com/charliek/strix
cd strix
cargo build --release
install -m 0755 target/release/strix ~/.local/bin/strix
```

## Requirements

| Requirement | Notes |
|-------------|-------|
| `git` on `PATH` | Required at runtime — strix shells out to `git` for staging mutations (stage / unstage / reset). The apt, pacman and Homebrew packages declare this dependency. |
| A truecolor terminal | Themes use 24-bit RGB. Ghostty, iTerm2, Alacritty, WezTerm, and most modern terminals qualify. |
| Rust 1.97.1 | **Only when building from source.** Pinned via `rust-toolchain.toml`; rustup/mise auto-install it. The prebuilt binaries have no build-time requirement. |

## Verify

```bash
strix --version
strix --help
```
