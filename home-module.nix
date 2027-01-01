self:
{ config, lib, pkgs, ... }:
let
  inherit (lib) mkEnableOption mkIf mkOption types;
  cfg = config.programs.launch-cat;
  toml = pkgs.formats.toml { };
  json = pkgs.formats.json { };

  projectDirs = lib.concatStringsSep ":" cfg.projectDirs;

  # "${input}/file" è una stringa, ma indica un file e non il suo contenuto.
  isText = value: builtins.isString value
    && !(lib.hasPrefix "${builtins.storeDir}/" value && !lib.hasInfix "\n" value);

  # Percorsi, derivazioni e input di flake sono già una cartella.
  templates =
    if lib.isStringLike cfg.templates then cfg.templates
    else pkgs.linkFarm "launch-cat-templates" (lib.mapAttrs (_: value:
      if isText value then pkgs.writeText "launch-cat-template" value else value
    ) cfg.templates);

  sources = lib.unique (lib.concatMap (t: lib.attrValues (t.files or { })) (cfg.settings.template or [ ]));

  # Gli errori di configurazione fermano la build invece di comparire al primo avvio.
  configFile = pkgs.runCommandLocal "launch-cat-config.toml" {
    source = toml.generate "launch-cat.toml" cfg.settings;
    templates = "${templates}";
  } ''
    install -Dm644 "$source" config/launch-cat/config.toml
    HOME="$PWD" XDG_CONFIG_HOME="$PWD/config" LAUNCH_CAT_PROJECTS_DIRS="$PWD/empty" \
      ${lib.getExe cfg.package} list
    # I collegamenti fuori dallo store (mkOutOfStoreSymlink) qui non sono leggibili.
    if [ -d "$templates" ]; then
      for file in ${lib.escapeShellArgs sources}; do
        if [ ! -f "$templates/$file" ] && [ ! -L "$templates/$file" ]; then
          echo "programs.launch-cat.templates: manca il file $file, citato in settings.template" >&2
          exit 1
        fi
      done
    fi
    cp "$source" "$out"
  '';
in
{
  options.programs.launch-cat = {
    enable = mkEnableOption "launch-cat, launcher per MangoWM";

    package = mkOption {
      type = types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.launch-cat-bin;
      defaultText = lib.literalExpression "launch-cat.packages.\${system}.launch-cat-bin";
      description = "Pacchetto da usare. Il predefinito è il binario della release.";
    };

    settings = mkOption {
      type = toml.type;
      default = { };
      example = lib.literalExpression ''
        {
          language = [ { name = "rust"; match = [ "Cargo.toml" ]; packages = [ "cargo" "rustc" ]; } ];
          template = [
            { name = "default"; files.".workspace.toml" = "workspace.toml"; }
          ];
          hooks.active = [ "trak" "beat" ];
        }
      '';
      description = "Contenuto di {file}`~/.config/launch-cat/config.toml`, controllato durante la build.";
    };

    templates = mkOption {
      type = types.either types.path (types.attrsOf (types.either types.lines types.path));
      default = { };
      example = lib.literalExpression ''
        {
          "workspace.toml" = ./workspace.toml;
          "envrc" = "use nix";
        }
      '';
      description = ''
        Sorgenti citati da `settings.template.*.files`: una cartella, oppure un
        insieme di file dati come testo o percorso. Una stringa che inizia con il
        percorso dello store Nix vale come percorso.
      '';
    };

    theme = mkOption {
      type = types.nullOr json.type;
      default = null;
      example = { colors.accent = "#7eb5ff"; };
      description = ''
        Contenuto di {file}`~/.config/launch-cat/theme.json`. Con `null` resta valido
        {file}`~/.config/desktop-theme.json`.
      '';
    };

    projectDirs = mkOption {
      type = types.listOf types.str;
      default = [ ];
      example = lib.literalExpression ''[ "''${config.home.homeDirectory}/src" ]'';
      description = ''
        Cartelle, con percorso assoluto, in cui cercare i progetti. Se vuoto:
        {file}`~/Develop`, {file}`~/Develop_tmp` e {file}`~/Work`.
      '';
    };

    systemd = {
      enable = mkEnableOption "il servizio utente di launch-cat" // { default = true; };
      target = mkOption {
        type = types.str;
        default = config.wayland.systemd.target;
        defaultText = lib.literalExpression "config.wayland.systemd.target";
        description = "Target della sessione grafica che avvia il servizio.";
      };
    };
  };

  config = mkIf cfg.enable {
    assertions = [
      {
        assertion = lib.all (d: lib.hasPrefix "/" d && !lib.hasInfix ":" d) cfg.projectDirs;
        message = "programs.launch-cat.projectDirs: servono percorsi assoluti senza due punti.";
      }
    ];

    home.packages = [ cfg.package ];
    home.sessionVariables = mkIf (cfg.projectDirs != [ ]) { LAUNCH_CAT_PROJECTS_DIRS = projectDirs; };

    xdg.configFile = lib.mkMerge [
      (mkIf (cfg.settings != { }) { "launch-cat/config.toml".source = configFile; })
      (mkIf (cfg.theme != null) {
        "launch-cat/theme.json".source = json.generate "launch-cat-theme.json" cfg.theme;
      })
      (mkIf (cfg.templates != { }) { "launch-cat/templates".source = templates; })
    ];

    systemd.user.services.launch-cat = mkIf cfg.systemd.enable {
      Unit = {
        Description = "launch-cat launcher service";
        PartOf = [ cfg.systemd.target ];
        After = [ cfg.systemd.target ];
        # Le finestre dei progetti sono figlie del servizio: un riavvio durante
        # l'attivazione le chiuderebbe.
        X-SwitchMethod = "keep-old";
      };
      Service = {
        ExecStart = "${lib.getExe cfg.package} daemon";
        Restart = "on-failure";
        RestartSec = 1;
      } // lib.optionalAttrs (cfg.projectDirs != [ ]) {
        # systemd espande %, e gli apici tengono insieme i percorsi con spazi.
        Environment = [ "\"LAUNCH_CAT_PROJECTS_DIRS=${lib.replaceStrings [ "%" ] [ "%%" ] projectDirs}\"" ];
      };
      Install.WantedBy = [ cfg.systemd.target ];
    };
  };
}
