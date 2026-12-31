# launch-cat

Launcher Rust ed egui per MangoWM. Richiede Linux x86_64 e una sessione MangoWM.

## Pacchetto precompilato

```sh
nix run github:AttilioGreco/nido#launch-cat-bin -- apps
nix build github:AttilioGreco/nido#launch-cat-bin
```

Per Home Manager aggiungere `inputs.launch-cat.packages.${pkgs.stdenv.hostPlatform.system}.launch-cat-bin` a `home.packages` dopo aver dichiarato l'input flake `github:AttilioGreco/nido`. Il pacchetto di default compila dai sorgenti. Il tarball Linux x86_64 richiede glibc 2.43 o successiva, libgcc, Wayland, xkbcommon e OpenGL. Il pacchetto Nix include le dipendenze runtime.

## Tema

launch-cat legge i colori da `~/.config/launch-cat/theme.json`; se non c'è, da `~/.config/desktop-theme.json`, comune alle altre applicazioni. Le chiavi mancanti mantengono i colori predefiniti.

```json
{ "colors": { "background": "#18181a", "surface": "#202023", "elevated": "#3a3a3f", "border": "#3a3a3f", "text": "#e6e6ea", "muted": "#b4b4bb", "accent": "#d8d8de" } }
```

## Sviluppo

Su NixOS, dalla radice del progetto, esegui uno dei due comandi.

```sh
just dev           # Applicazioni
just dev projects  # Progetti
```

La ricetta attiva automaticamente la shell Nix di launch-cat. Se è già attiva, usa direttamente Cargo. Per eseguire i controlli manuali usa la stessa shell.

```sh
nix develop
cargo build --locked
cargo test --locked
bash tests/session.sh
```

Il test di sessione usa un socket temporaneo e simula mmsg e Alacritty.

## Installazione locale per Home Manager

```sh
mkdir -p ~/.local/share
nix build .#launch-cat-bin --out-link ~/.local/share/launch-cat
~/.local/share/launch-cat/bin/launch-cat apps
```

Il modulo MangoWM di nixOS avvia il servizio al login. Per provarlo manualmente avviare `launch-cat daemon` nel terminale della sessione e usare un altro terminale per i comandi successivi. Dopo un aggiornamento riavviare il servizio utente.

## Progetti

Adattare [l'esempio](examples/nixos.toml) e salvarlo come `.workspace.toml` nella radice del progetto. Leggere i comandi prima di autorizzarli.

```sh
launch-cat list
launch-cat allow /percorso/progetto
launch-cat open /percorso/progetto
launch-cat projects
launch-cat watch --json
```

Usare il percorso completo del binario se assente dal PATH. La ricerca parte da ~/Develop, ~/Develop_tmp e ~/Work (tre livelli). Per cambiarli impostare LAUNCH_CAT_PROJECTS_DIRS con percorsi separati da due punti. Ogni modifica al file richiede una nuova autorizzazione.

## Limiti del prototipo

- Il selettore ricostruisce l'indice a ogni apertura. Il servizio serializza gli avvii e conserva le sessioni in memoria.
- I tag 1–5 vengono cercati su HDMI-A-1 o sul primo monitor disponibile. Gli split seguono l'ordine dell'albero. I rapporti sono usati solo in anteprima.
- Il rilevamento tramite PID è adatto a terminali separati. Applicazioni che riusano un processo o richiedono oltre tre secondi possono lasciare un avvio parziale.
- Il listener Eww controlla ogni secondo la finestra focalizzata. Dopo il riavvio del servizio le associazioni vanno perse.

## Release

Da `main` pulito, con il remoto `origin` configurato per il push, eseguire `nix develop`. La shell include `just` e `cargo-release`.

| Comando | Risultato |
|---|---|
| `just version` | Versione di Cargo.toml |
| `launch-cat --version` o `launch-cat -V` | Versione compilata nel binario |
| `just check` | Formattazione, Clippy, test, build e sessione simulata |
| `just release-check` | Simulazione della prossima patch |
| `just release` | Prossima patch, con conferma |
| `just release minor` o `just release 0.2.0` | Incremento minor o versione esplicita |

Aggiungere le note sotto `## Unreleased` in CHANGELOG.md e committarle prima della release. Usare versioni stabili X.Y.Z. Cargo-release aggiorna manifest, lock e changelog, esegue i controlli e invia il commit di release su main. La pubblicazione su crates.io è disabilitata.

Il workflow Release prepara il tarball x86_64 e SHA256SUMS, aggiorna package-bin.nix, prova il binario installato e invia insieme il commit Nix e il tag. GitHub Actions deve avere accesso in scrittura a main e ai tag. Attendere la fine del workflow e usare `git pull --ff-only --tags` prima della release successiva. Se la build si interrompe prima del tag, si può rilanciare Release da Actions su main dopo la correzione.
