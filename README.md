# launch-cat

Launcher Rust ed egui per MangoWM. Richiede Linux x86_64 e una sessione MangoWM.

## Pacchetto precompilato

```sh
nix run github:AttilioGreco/launch-cat#launch-cat-bin -- apps
nix build github:AttilioGreco/launch-cat#launch-cat-bin
```

Il pacchetto di default compila dai sorgenti. Il tarball Linux x86_64 richiede glibc 2.43 o successiva, libgcc, Wayland, xkbcommon e OpenGL. Il pacchetto Nix include le dipendenze runtime.

## Home Manager

Il flake fornisce un modulo che installa launch-cat, avvia il servizio e gestisce configurazione, template e tema. Dichiarare l'input:

```nix
inputs.launch-cat = {
  url = "github:AttilioGreco/launch-cat";
  inputs.nixpkgs.follows = "nixpkgs";
};
```

Poi, nella configurazione di Home Manager, con `inputs` passato in `extraSpecialArgs`:

```nix
{ inputs, config, ... }:
{
  imports = [ inputs.launch-cat.homeModules.default ];

  programs.launch-cat = {
    enable = true;
    projectDirs = [ "${config.home.homeDirectory}/src" ];

    # Stessa struttura di config.toml.
    settings = {
      language = [
        { name = "rust"; match = [ "Cargo.toml" ]; packages = [ "cargo" "rustc" ]; }
        { name = "go"; match = [ "go.mod" ]; packages = [ "go" "gopls" ]; }
      ];
      template = [
        {
          name = "codice";
          language = true;
          files = {
            ".workspace.toml" = "workspace.toml";
            ".envrc" = "envrc";
            "shell.nix" = "shell.nix";
          };
        }
        { name = "default"; files.".workspace.toml" = "workspace.toml"; }
      ];
    };

    # Sorgenti citati da `files`: testo, percorsi o un'intera cartella (templates = ./templates;).
    templates = {
      "workspace.toml" = ./workspace.toml;
      "shell.nix" = ./shell.nix;
      "envrc" = "use nix";
    };
  };
}
```

| Opzione | Predefinito | Uso |
|---|---|---|
| `package` | `launch-cat-bin` | Pacchetto installato |
| `settings` | `{ }` | `config.toml`: [template](#template), [linguaggi](#linguaggi) e [hook](#hook) |
| `templates` | `{ }` | File o cartella in `~/.config/launch-cat/templates` |
| `theme` | `null` | `theme.json`, per esempio `{ colors.accent = "#7eb5ff"; }` |
| `projectDirs` | `[ ]` | Cartelle dei progetti, con percorso assoluto |
| `systemd.enable` | `true` | Servizio utente |
| `systemd.target` | `wayland.systemd.target` | Target della sessione che avvia il servizio |

Chi ha già un `config.toml` può riusarlo con `settings = lib.importTOML ./config.toml;`. Un'opzione sconosciuta o un template mancante fanno fallire la build. Negli hook conviene il percorso completo del programma, per esempio `lib.getExe pkgs.hello`.

L'attivazione non riavvia il servizio, perché chiuderebbe le finestre dei progetti aperti. I template nuovi valgono subito; per hook, `projectDirs` e aggiornamenti del pacchetto eseguire `systemctl --user restart launch-cat` quando i progetti sono chiusi, oppure rifare il login. Chi avvia già il servizio con una propria unità deve rimuoverla e chiudere i progetti prima della prima attivazione.

Le scorciatoie restano nella configurazione di MangoWM:

```
bind=SUPER,d,spawn,launch-cat apps
bind=SUPER,p,spawn,launch-cat projects
```

Perché le finestre finiscano dove dice il layout, MangoWM deve usare `dwindle` con le divisioni manuali:

```
tag_rule=id:*,layout_name:dwindle
dwindle_manual_split=1
```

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

Il test di sessione usa un socket temporaneo e simula mmsg, Alacritty e swayidle. `bash tests/home-manager.sh` costruisce il modulo Home Manager e ne controlla i file; richiede Nix.

## Senza Home Manager

Avviare `launch-cat daemon` nella sessione MangoWM, per esempio con un servizio utente. Senza servizio funzionano le applicazioni e l'elenco dei progetti, ma non la loro apertura.

## Progetti

È un progetto ogni cartella con un `.git` o un `.workspace.toml`. La ricerca parte da ~/Develop, ~/Develop_tmp e ~/Work (tre livelli); per cambiarli impostare LAUNCH_CAT_PROJECTS_DIRS con percorsi separati da due punti. I sottomoduli, `node_modules`, `target` e `vendor` sono esclusi.

Il servizio tiene l'elenco in memoria: il selettore si apre con quello noto e intanto lo aggiorna, quindi un progetto appena clonato può comparire alla seconda apertura. LAUNCH_CAT_PROJECTS_DIRS vale nell'ambiente del servizio. Senza servizio il selettore cerca da sé.

`.workspace.toml` descrive finestre e layout ([esempio](examples/nixos.toml)). `project.name` vale di default il nome della cartella; `project.tag` (1–5) è il tag MangoWM preferito, usato se libero.

Un'applicazione che apre la finestra da un altro processo, come VS Code, va descritta con `app_id`:

```toml
editor = { argv = ["code", "--new-window", "."], app_id = "code" }
```

La finestra deve essere nuova: se VS Code ha già aperta quella cartella, launch-cat non la trova e segnala un errore. `mmsg get all-clients` mostra gli `appid` delle finestre aperte.

```sh
launch-cat list
launch-cat allow /percorso/progetto
launch-cat open /percorso/progetto
launch-cat projects
launch-cat watch --json
```

Un `.workspace.toml` già presente va letto e autorizzato con `allow`, di nuovo a ogni modifica.

### Template

Alla prima apertura di un repository senza `.workspace.toml`, launch-cat crea i file del primo template che corrisponde. Non sovrascrive quelli esistenti. Il `.workspace.toml` creato così è già autorizzato; per `.envrc` serve comunque `direnv allow`. Senza template si apre un solo terminale e non viene creato nulla.

I template si definiscono in `~/.config/launch-cat/config.toml`, con i sorgenti in `~/.config/launch-cat/templates/`. Possono creare qualsiasi file; se manca `.workspace.toml`, ne viene creato uno con un solo terminale. Per partire dagli esempi:

```sh
mkdir -p ~/.config/launch-cat
cp -r examples/config.toml examples/templates ~/.config/launch-cat/
```

### Linguaggi

Ogni `[[language]]` indica i file che lo identificano, cercati nella cartella del progetto e un livello sotto. Un progetto può averne più di uno. I nomi compaiono nel selettore e scriverne uno, per esempio `rust`, mostra solo quei progetti.

Nei file dei template `{{packages}}` diventa l'elenco dei pacchetti di tutti i linguaggi trovati. Un template con `language = true` vale solo se ne è stato trovato almeno uno.

### Hook

Gli hook sono spenti finché non si impostano `active` o `inactive`. `[hooks]` esegue `active` nella cartella del progetto che ha il focus, subito e poi ogni `interval` secondi. Esegue `inactive` quando il focus passa altrove, la finestra si chiude o non c'è attività per `idle` secondi. L'inattività è rilevata da swayidle: se manca o termina, gli hook si fermano. Dopo una modifica agli hook riavviare il servizio.

L'esempio, commentato, invia le ore a Hours Bot con `trak`, che deve essere nel PATH del servizio e aver eseguito `trak login`. Il progetto va collegato una volta con `trak link` o `trak new-project`. I terminali senza comando sono esclusi perché li conta già `trak hook`; `shells = true` li include.

## Limiti del prototipo

- Il servizio serializza gli avvii e conserva le sessioni in memoria.
- I tag 1–5 vengono cercati su HDMI-A-1 o sul primo monitor disponibile. Gli split seguono l'ordine dell'albero. I rapporti sono usati solo in anteprima.
- Il rilevamento tramite PID è adatto a terminali separati. Applicazioni che riusano un processo o richiedono oltre tre secondi possono lasciare un avvio parziale.
- Un comando lungo lasciato in una shell con `trak hook` continua a contare (al massimo due ore) anche mentre si lavora in un'altra finestra del progetto: in quel periodo le ore si sommano.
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

## Licenza

[MIT](LICENSE).
