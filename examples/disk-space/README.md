# Disk space

Shows what's taking up the space in a folder or a whole disk: a tree, a cushioned treemap and a legend of the kinds of
file. It only looks: nothing in it can move, change or delete a file.

![The tree, the legend and the treemap](shots/dark.png)

## Run it

From `examples/`:

```sh
cargo run --release -p disk-space              # choose a folder, or drop one on the window
cargo run --release -p disk-space -- <folder>
```

Use `--release`: shading a large map is much slower without it.

## Use it

- Press the map to select a file and find it in the tree. Press twice to go one folder in. The names over the map go back out.
- Right press the map or a row to show a file in Finder or Explorer, read its folder again, or copy its path.
- Type part of a name, or a pattern such as `*.log`, to light what matches. Enter goes to the next biggest.
- Press kinds in the legend to light them. The eight biggest have colours of their own, and keep them on a reload.
- Leave out files under a chosen size, from the totals too.

| Keys (Control, or Command) | |
| --- | --- |
| R, or F5 | Read everything again |
| Shift R | Read the selected folder again |
| O | Open a folder |
| F | Highlight by name |
| E | Show in Finder or Explorer |
| Down, Up | Zoom in to the selected folder, zoom out |
| Arrows alone | Move over the map or tree; left and right close and open folders |
| Backspace, Escape | Zoom out; Escape clears a highlight first |

## How it counts

- Sizes are what's allocated on disk, or the apparent size if chosen. A file with several names counts once, at the
  name whose path sorts first.
- Symbolic links and other disks aren't followed. On macOS the data volume is reached through `/Users`,
  `/Applications` and so on, and `/System/Volumes/Data` is left out as the mount it is, so nothing counts twice.
- What couldn't be read is counted and listed.
- macOS asks before an application looks in folders such as Documents, once for each. Those in your home folder are left
  out and listed, with a button to include them. With Full Disk Access, or when you open one yourself, they're read.
- Folders that are only online are listed and not downloaded.

## Reloading

A folder's date doesn't change when a file in it grows, so skipping folders by date would show wrong sizes. A reload reads
every folder again, with many files to a system call, and the old view stays until it's done. For something quicker,
read one folder again: the rest is then as old as the last full read.

## Known limits

- Copies that share their storage (APFS clones) and snapshots aren't told apart, so a total can be more than the disk holds.
- The space folders themselves take isn't counted.
- Paths longer than the system allows in one call are listed as not read.
- The Windows and Linux readers are compiled or tested only on macOS so far.
- With ReFS on Windows, files are told apart by 64 bits of a 128 bit number.

`cargo test --release -p disk-space -- --ignored --nocapture speed` measures it on the folder in `DISK_SPACE_MEASURE`.
