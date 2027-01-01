# Changelog

## Unreleased

- Licenza MIT.

## 0.4.0 - 2027-01-01

- Il flake fornisce un modulo Home Manager, `homeModules.default`, per pacchetto, servizio, configurazione, template, tema e cartelle dei progetti.
- Nella configurazione di esempio gli hook sono commentati: il conteggio delle ore si attiva solo per scelta.
- `app_id` nelle finestre di `.workspace.toml`, per applicazioni come VS Code che usano un processo già aperto.

## 0.3.0 - 2026-12-31

- Nido ora si chiama `launch-cat`: cambiano comando, pacchetti Nix, app_id, `~/.config/launch-cat`, `LAUNCH_CAT_PROJECTS_DIRS` e il file di progetto, ora `.workspace.toml`. I vecchi nomi non vengono letti e i progetti vanno riautorizzati.
- Ogni repository Git è un progetto, anche senza `.workspace.toml`.
- Template per tipo di progetto: alla prima apertura creano i file mancanti.
- Hook eseguiti mentre un progetto ha il focus, per esempio per contare le ore con `trak`.
- `project.name` è facoltativo e `project.tag` sceglie il tag preferito.
- Riconosciuti più linguaggi per progetto, mostrati e ricercabili nel selettore; `shell.nix` generato con i pacchetti di tutti.
- Il servizio tiene in memoria l'elenco dei progetti.

## 0.2.0 - 2026-12-27

- Aggiunti `nido --version`, `-V` e l'aiuto da terminale.
- Aggiunti i controlli CI e la pubblicazione automatica del pacchetto Linux x86_64.
- Le applicazioni mostrano la propria icona.
- I colori si leggono da `~/.config/nido/theme.json` o dal tema comune `~/.config/desktop-theme.json`.

## 0.1.0

- Prima anteprima del launcher per applicazioni e progetti MangoWM.
