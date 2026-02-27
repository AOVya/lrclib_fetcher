# lrc_fetcher

Recursively scans for FLAC files, extracts metadata, and downloads synced lyrics from [lrclib.net](https://lrclib.net). Skips files with existing `.lrc` counterparts.

## Usage

Requires `LRCSRCH_FOLDER` environment variable.

```bash
export LRCSRCH_FOLDER="/path/to/music"
cargo run --release
```

## Installation & Daemon Setup

### 1. Build Binary

```bash
cargo build --release
```

### 2. Configure Service

Edit `lrc_fetcher.service` to set `LRCSRCH_FOLDER` and the ExecStart to point to the path of the compiled binary.

```ini
[Service]
Environment="LRCSRCH_FOLDER=/path/to/music"
```

Copy units to systemd:

```bash
sudo cp lrc_fetcher.service lrc_fetcher.timer /etc/systemd/system/
```

### 3. Customize Timer

For instance, this runs daily at 03:00.

```ini
[Timer]
OnCalendar=*-*-* 03:00:00
Persistent=true
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now lrc_fetcher.timer
```
