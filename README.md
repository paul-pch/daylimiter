# Daylimiter

Suivi perso des tâches du jour, chiffrées en points : **100 points = une journée**.
Le score du jour (points des tâches `done`) mesure la qualité du chiffrage : l'objectif est 100.

Un seul binaire Linux, lancé dans WSL2 comme service systemd utilisateur, qui sert sur `127.0.0.1:7420` :

- l'interface web (embarquée, fonctionne hors ligne) → `http://localhost:7420` depuis le navigateur Windows ;
- une API REST JSON + un flux SSE (temps réel) ;
- un endpoint **MCP** (streamable HTTP) sur `/mcp` pour Claude Code ou tout client MCP.

Spécification : [docs/SPEC.md](docs/SPEC.md).

## Installation (WSL2)

Prérequis : Rust ≥ 1.89 (`rustup`), `make`.

1. Activer systemd dans la distro, dans `/etc/wsl.conf` :

   ```ini
   [boot]
   systemd=true
   ```

   puis, côté Windows :

   ```powershell
   wsl --shutdown
   ```

2. Démarrer les services utilisateur sans session ouverte :

   ```bash
   loginctl enable-linger $USER
   ```

3. Vérifier le fuseau horaire (le jour courant est la date **locale** du processus) :

   ```bash
   timedatectl
   ```

4. Installer et démarrer :

   ```bash
   make install
   ```

   Le binaire est installé dans `~/.cargo/bin/daylimiter`, le unit dans `~/.config/systemd/user/`.

### Distro arrêtée en l'absence de session

WSL2 peut arrêter la distro (ou la VM) quand plus aucune session n'est ouverte, ce qui coupe le service.
**À vérifier sur la machine** : fermer tous les terminaux WSL, attendre quelques minutes, puis ouvrir
`http://localhost:7420`. Si la page ne répond plus, deux contournements possibles :

- `%UserProfile%\.wslconfig` : `[wsl2]` puis `vmIdleTimeout=-1` (garde la VM active) ;
- une tâche planifiée Windows « à l'ouverture de session » qui garde la distro vivante :
  `wsl.exe -d <distro> --exec sleep infinity` (lancée masquée).

Documenter ici le contournement retenu.

## Exploitation

| Commande | Effet |
|---|---|
| `make install` | build + installation + `enable` + `restart` du service |
| `make uninstall` | retire service et binaire (les données sont conservées) |
| `make restart` | redémarre le service |
| `make logs` | suit le journal (`journalctl --user -u daylimiter -f`) |
| `make status` | état du service |
| `make test` | tests Rust + tests JS (`node --test`) |
| `make check` | `cargo fmt --check` + `clippy -D warnings` |

Configuration (variables d'environnement, à poser dans le unit via `systemctl --user edit daylimiter`) :

| Variable | Défaut | Rôle |
|---|---|---|
| `DAYLIMITER_PORT` | `7420` | port d'écoute (toujours sur `127.0.0.1`) |
| `DAYLIMITER_FILE` | `~/.local/share/daylimiter/tasks.json` | fichier de données |
| `RUST_LOG` | `info` | niveau de log |

Si le fichier de données est invalide (JSON cassé, version inconnue), le service **refuse de démarrer**
et ne touche pas au fichier : corriger le fichier (voir `make logs`), puis `make restart`.

## Claude Code (MCP)

Depuis WSL ou Windows (forwarding localhost de WSL2) :

```bash
claude mcp add --transport http daylimiter http://localhost:7420/mcp
```

Tools exposés : `list_tasks`, `add_task`, `update_task`, `delete_task`, `list_days`.
Seules les tâches du jour sont modifiables ; les erreurs renvoient les mêmes codes que l'API REST
(`invalid_input`, `not_found`, `read_only`, `storage`).

## API REST

| Méthode | Route | Corps | Réponse |
|---|---|---|---|
| GET | `/api/days` | — | `{ today, days: [{date, score, planned}], trend: {avg_gap, on_target, total} }` |
| GET | `/api/days/{date}` | — | `{ date, readonly, score, planned, tasks }` |
| POST | `/api/tasks` | `{ title, points, status? }` | `201` + tâche |
| PATCH | `/api/tasks/{id}` | `{ title?, points?, status? }` | tâche |
| DELETE | `/api/tasks/{id}` | — | `204` |
| GET | `/api/events` | — | SSE, événement `changed` `{ date }` |
| GET | `/healthz` | — | `ok` |

Erreurs : `{ "error": "<code>", "message": "…" }` — `400 invalid_input`, `404 not_found`,
`409 read_only`, `500 storage`.

## Développement

```bash
DAYLIMITER_FILE=/tmp/dl.json DAYLIMITER_PORT=7421 cargo run -p daylimiter-server
```

```
crates/core/     modèle, règles métier, stockage (aucune dépendance web)
crates/server/   binaire daylimiter : axum, REST, SSE, MCP, assets embarqués
contrib/         unit systemd utilisateur
```

## Licences

Polices Inter et JetBrains Mono sous SIL Open Font License 1.1
(`crates/server/assets/fonts/*-OFL.txt`).
