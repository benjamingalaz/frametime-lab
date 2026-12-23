# frametime-lab

Your FPS counter says 60. Your eyes say otherwise. This finds out who is right.

![Frame-time graph of a stuttering log](docs/stuttery.svg)

Both example logs average 60 FPS. One is smooth. The other freezes 34 times in 30 seconds:

```text
$ frametime-lab examples/steady.csv examples/stuttery.csv

examples/steady.csv  (1800 frames, 30.0 s)
  average       60.0 FPS
  1% low        57.8 FPS
  stutters         0

examples/stuttery.csv  (1800 frames, 30.0 s)
  average       60.0 FPS
  1% low         7.5 FPS
  stutters        34
    at   16.7 s: 167.7 ms, when 15.0 ms was normal
```

(Shortened. The real output also has a graph, the 0.1% low, the median, p99 and time over budget.)

## Use it

You need [Rust](https://rustup.rs). There are no other dependencies.

```bash
git clone https://github.com/benjamingalaz/frametime-lab
cd frametime-lab
cargo run --release -- examples/stuttery.csv --svg graph.svg
```

| Option | What it does |
| --- | --- |
| a second log | compares both, on the same scale |
| `--app game.exe` | keeps one program from a log that recorded several |
| `--column name` | picks the frame-time column, in milliseconds |
| `--target 30` | sets the frame rate you are aiming for (60 if you say nothing) |
| `--svg file.svg` | saves a graph of the first log |

## Which logs it reads

Any CSV with one frame per row and a column in milliseconds. It looks for `FrameTime`, `MsBetweenPresents` and `MsBetweenAppStart`, the names used by [PresentMon](https://github.com/GameTechDev/PresentMon) and tools built on it. For anything else, use `--column`.

## What the numbers mean

- **1% low:** take the slowest 1% of frames, average them, and turn that into FPS. Other tools use the 99th percentile instead, so compare numbers only from the same tool.
- **Stutter:** a frame that takes at least twice the median of the 30 frames on each side of it, and at least 8 ms more. A scene that is slow the whole time is not a stutter. It is just slow.
- **The graph keeps the worst frame of each slice.** Averaging would hide what you came to find.

The example logs are synthetic, so they show the idea and not a real game.

## Tests

```bash
cargo test
```

MIT license.
