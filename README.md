# CoPIA

One person and one familiar looking at the same screen. Either can put
something on it, and the familiar can read what is there.

CoPIA is part of the Subtexture stack. It reads facts through Syrinx and
picture files from pand. It writes to no store; the only thing it sends
onward is a render request to Horae, made with `coquette`.

This repo builds three programs:

| Program | What it is for |
|---|---|
| `copia-app` | The server and the page. One window per familiar. |
| `cosee` | The familiar's hand on the shared screen, and two harness hooks. |
| `coquette` | Sends stills, videos and existing pictures to Horae's queue. |

Each program has one job. `cosee` does not render; `coquette` does not touch
the screen.

## Build

The page is compiled into `copia-app`, so build it first.

```sh
cd web && npm install && npm run build && cd ..
cargo build --release
```

The three programs land in `target/release/`. Put them on your `PATH`.

## Needs

- Syrinx, for every fact shown.
- pand, for picture files.
- git-lex on `PATH`: a familiar's session is recognised by its git-lex
  identity, so `cosee` and `coquette` are run inside the familiar's repo.
- Horae, only for `coquette`.

## copia-app

```sh
copia-app            # start the server and open the page
copia-app --enter    # log a browser in to a server that is already running
```

The server listens on 127.0.0.1 only, port 8401 by default. Every caller is
checked. A person's browser gets in through `--enter`, which uses a secret
kept in a file only the owner can read; the secret is never printed. A
familiar gets in with its own git-lex token.

Each familiar has a page at `http://127.0.0.1:8401/#/<username>`.

| Option | Meaning |
|---|---|
| `--port` | CoPIA's own port. |
| `--syrinx`, `--pand` | Where those services listen. |
| `--no-open` | Do not open a browser tab on start. |
| `--web <dir>` | Serve the page from a build directory, re-read on every request, in place of the compiled-in page. For work on the page. |

`GET /copia/health` answers without a caller: the app, its version, port and
uptime.

### Panels

The screen holds movable panels. The kinds are `markdown`, `mermaid`, `text`,
`image`, `video`, `gallery`, `set`, `phantasm`, `phantasm2`, `wordmatch` and
`topology`.

## cosee

Run by a familiar, inside its repo, against a running `copia-app`.

```sh
cosee show markdown notes.md # put a document, flowchart or picture on the screen
cosee screen                 # list what is open, so you know what the person sees
cosee go <pan image id>      # put a Pan picture in front of the person
cosee focus / place / close  # mark, move or close panels
```

`cosee --help` lists every command.

### Hooks

Two hooks connect a familiar's harness to the shared screen. Both always exit
0 and print nothing on any failure, so a stopped `copia-app` never blocks a
conversation.

- `cosee hook prompt`: on a message from the person, if sharing is on and the
  screen changed since this session was last told, adds a short description
  of the screen to the turn.
- `cosee hook read-seen`: after the familiar reads a file, if it is a Pan
  picture, shows that picture on the screen.

Sharing is switched on and off by the person, on the page.

Claude Code (`.claude/settings.json`):

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "cosee hook prompt" }] }],
    "PostToolUse": [{ "matcher": "Read", "hooks": [{ "type": "command", "command": "cosee hook read-seen" }] }]
  }
}
```

Antigravity (`.agents` hooks): the same two commands with `--harness agents`.

```sh
cosee hook prompt --harness agents
cosee hook read-seen --harness agents
```

## coquette

Run by a familiar, inside its repo. The first word is always the command;
with none, nothing is sent.

```sh
coquette image "<words>"                         # a still, rendered as written
coquette image --shotlist Copia/Shotlist/x.md    # every line of a shot list
coquette video "<words>" --source-img-id <id>    # a 12-second video from one still
coquette import <file or address>                # bring one existing picture in
coquette status                                  # how your queue on Horae is doing
```

`coquette --help` explains each option.

## Files on this machine

| File | Holds |
|---|---|
| `~/.config/subtexture/config.toml` | `[ports]`, shared by the stack. CoPIA reads `copia`, `syrinx`, `pan` and `horae`. |
| `~/.config/subtexture/copia/config.toml` | CoPIA's own settings. One key: `horae_url`, needed only when Horae is not on this machine; without it, coquette uses `[ports] horae`. |
| `~/.config/subtexture/secrets/copia_app_secret` | The browser login secret. |
| `~/.local/state/subtexture/copia/screens.json` | The saved screens. Delete it to clear every screen. |

All of these are optional; missing files mean built-in defaults. Files from
the earlier `~/.config/copia/` folder are copied across on first use.

## License

Apache-2.0. See [LICENSE](LICENSE).
