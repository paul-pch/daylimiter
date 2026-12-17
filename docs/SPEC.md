# SPEC — Daylimiter (V0, version web)

> Application perso de suivi de tâches quotidiennes, pondérées en points.
> Serveur web local (Rust) tournant dans WSL comme service systemd utilisateur, interface dans le
> navigateur Windows, MCP en HTTP pour l'IA.

## 0. Arbitrages (écarts / précisions par rapport à la spec d'origine)

- **Nom** : Daylimiter → binaire `daylimiter`, crates `daylimiter-core` / `daylimiter-server`,
  variables `DAYLIMITER_PORT` / `DAYLIMITER_FILE`, données `~/.local/share/daylimiter/tasks.json`,
  unit `daylimiter.service`.
- **Verdict** : tolérance ±5, alignée sur la tendance : `< 95` reste N pts ; `95..=105` chiffrage
  juste (`Pile 100` à 100 exactement) ; `> 105` vu trop court.
- **Rétention** : 14 jours calendaires ; jours ouverts le week-end comptés dans les stats (assumé).
- **Tâches reportées** : mêmes points ; tout reste modifiable sur `today`, aucun verrouillage.
- **Sécurité locale** : en plus de l'écoute sur `127.0.0.1`, toute requête dont l'en-tête `Host`
  n'est pas `localhost` / `127.0.0.1` / `[::1]` est refusée (403, protection DNS rebinding).
- **Navigation précédent / suivant** : se fait entre jours **existants** (pas de jours vides).
- **Édition inline** : perte du focus = annulation (comme Échap).
- **Histogramme** : les barres sont cliquables (navigation vers le jour).

## 1. Objectif

Mesurer la qualité de mon chiffrage au quotidien.

- Budget fixe : **100 points / jour** = ma capacité de travail d'une journée.
- Chaque tâche est chiffrée en points (fraction de ma journée, pas des story points).
- **Score du jour** = somme des points des tâches `done` du jour. Objectif : 100.
- Une IA (Claude Code en priorité, tout client MCP) met à jour les tâches au fil du travail via MCP.

## 2. Périmètre

### V0
- **Un seul binaire** `daylimiter` (Linux, WSL2) qui sert : l'interface web (embarquée), une API
  REST JSON, un endpoint **MCP streamable HTTP**, un flux **SSE**.
- Service **systemd utilisateur**.
- Stockage dans un **fichier JSON local unique**.

### Hors V0
- Authentification (écoute sur `127.0.0.1` uniquement).
- Widget / PWA, thème clair, réordonnancement des tâches.
- Synchronisation multi-machines.
- MCP en stdio (un seul processus écrivain).

## 3. Architecture

```
daylimiter/
├── Cargo.toml              # workspace
├── Makefile                # install / uninstall / restart / logs / test / check
├── contrib/daylimiter.service
├── crates/
│   ├── core/               # modèle, règles métier, stockage (aucune dépendance web)
│   └── server/             # binaire daylimiter : axum + REST + SSE + MCP + assets
│       └── assets/         # index.html, app.js, style.css, fonts/
```

- `core` contient **toute** la logique métier ; testable sans réseau.
- `server` est une couche fine : REST et MCP appellent les mêmes fonctions (`App`) → mêmes règles,
  mêmes erreurs.
- **Le serveur est le seul processus qui écrit le fichier.** Pas de lock inter-processus.
- Assets embarqués (`include_bytes!`), pas de chaîne de build front, pas de CDN.

```
Navigateur Windows ──HTTP──┐
                           ├──> localhost:7420 (forwarding WSL2) ──> daylimiter (axum)
Claude Code (Win ou WSL) ──┘                                            │
                                                                 Mutex<Store>
                                                                        │
                                                  ~/.local/share/daylimiter/tasks.json
```

## 4. Modèle de données

- Emplacement : `$XDG_DATA_HOME/daylimiter/tasks.json` (défaut `~/.local/share/...`), surchargeable par `DAYLIMITER_FILE`.
  Dossier créé au démarrage.
- Format :

```json
{
  "version": 1,
  "days": {
    "2026-12-09": {
      "tasks": [
        { "id": "p81xq0", "title": "Migration pipeline CI", "points": 40, "status": "doing" }
      ]
    }
  }
}
```

- `days` : `BTreeMap<NaiveDate, Day>`, clé `YYYY-MM-DD`, date **locale** du processus.
- `id` : 6 caractères `[a-z0-9]`, unique dans le fichier, stable.
- `title` : non vide après trim. `points` : entier > 0, obligatoire. `status` : `todo|doing|done`.
- Ordre du tableau = ordre d'affichage. Version inconnue refusée.

## 5. Stockage & concurrence

- État chargé au démarrage dans un `Store` sous `std::sync::Mutex` (sections courtes, pas d'`await`).
- Mutation, sous lock, sur une **copie** : rollover → modification → purge → écriture atomique
  (`tasks.json.tmp`, `fsync`, `rename`, `fsync` du dossier) → remplacement de l'état mémoire →
  événement SSE.
- Échec d'écriture : état mémoire inchangé, erreur `storage` (HTTP 500 / erreur MCP).
- Fichier invalide au démarrage : le serveur refuse de démarrer (exit ≠ 0), fichier intact.
- Fichier absent : état vide, fichier créé à la première écriture.

## 6. Règles métier

### 6.1 Rollover
Si `today` n'existe pas : créer le bloc, y copier (nouvel id) les tâches `todo`/`doing` du jour
existant le plus récent avant `today` ; bloc d'origine inchangé. Puis y **déplacer** toutes les
tâches de la file « plus tard » (même id), qui est vidée.

Déclenché au démarrage, avant toute lecture ou mutation (REST et MCP), et par une tâche de fond
chaque minute (→ événement SSE). `today` vient d'un trait `Clock` injectable.

### 6.1 bis Plus tard
File `later` sans date (champ racine de `tasks.json`, absent si vide). Reporter une tâche du jour
la retire du jour (et de son `planned`) et la remet en `todo` ; elle peut être remise sur le jour
ou supprimée. Toute la file revient sur le jour courant au rollover : le matin, on re-reporte ce
qu'on ne garde pas. Non concernée par la rétention.

### 6.2 Rétention
14 derniers jours calendaires (today inclus), purge à chaque écriture.

### 6.3 Score & couleur
- `score = Σ points done`, `planned = Σ points`.
- Couleur HSL interpolée linéairement (côté front, `scoreColor` dans `app.js`) :
  0 → `hsl(217, 91%, 60%)`, 100 → `hsl(142, 71%, 45%)`, ≥ 120 → `hsl(0, 84%, 60%)`.
  Thème clair : 0 → `hsl(217, 91%, 48%)`, 100 → `hsl(142, 71%, 33%)`, ≥ 120 → `hsl(0, 74%, 48%)`.

### 6.4 Jours passés
Lecture seule (REST et MCP).

### 6.5 Tendance
Sur les jours terminés (hors `today`) : `avg_gap = round(moyenne(|score − 100|))` (`null` si aucun
jour), `on_target = #{ |score − 100| ≤ 5 }`, `total`.

## 7. API REST

Base `http://127.0.0.1:7420`.

| Méthode | Route | Corps | Réponse |
|---|---|---|---|
| GET | `/` | — | index.html |
| GET | `/assets/*` | — | JS, CSS, polices |
| GET | `/api/days` | — | `{ today, days: [{date, score, planned}], trend: {avg_gap, on_target, total}, later }` (`later` = nb de tâches reportées) |
| GET | `/api/days/{date}` | — | `{ date, readonly, score, planned, tasks }` |
| POST | `/api/tasks` | `{ title, points, status? }` | `201` + tâche |
| PATCH | `/api/tasks/{id}` | `{ title?, points?, status? }` | tâche |
| DELETE | `/api/tasks/{id}` | — | `204` (tâche du jour ou de « plus tard ») |
| POST | `/api/tasks/{id}/defer` | — | tâche (déplacée vers « plus tard ») |
| POST | `/api/tasks/{id}/restore` | — | tâche (remise sur le jour) |
| GET | `/api/later` | — | `{ planned, tasks }` |
| GET | `/api/events` | — | SSE |
| GET | `/healthz` | — | `200 ok` |

Erreurs `{ "error", "message" }` : `400 invalid_input` (dont corps JSON invalide), `404 not_found`,
`409 read_only`, `500 storage`.

SSE : événement `changed` `{ date }` après chaque écriture réussie (REST, MCP, rollover) ;
keep-alive 15 s ; flux fermé à l'arrêt du serveur.

## 8. MCP

`/mcp`, streamable HTTP, `rmcp` 3. Tools : `list_tasks(date?)`, `add_task(title, points, status?)`,
`update_task(id, title?, points?, status?)`, `delete_task(id)`, `list_days()`, `defer_task(id)`,
`restore_task(id)`, `list_later()`. Erreurs métier
renvoyées en résultat d'outil `isError: true` avec le JSON `{ error, message }` (mêmes codes que REST).

```
claude mcp add --transport http daylimiter http://localhost:7420/mcp
```

## 9. Interface web

Maquette : https://claude.ai/artifact/MgQ1u1BXxcTgUeToWgAWAN.

- JS vanilla, rendu par zones à partir de l'état ; `EventSource` avec reconnexion (pastille rouge
  si coupé) ; colonne centrée max 820 px (typo agrandie ≥ 900 px, marges réduites ≤ 480 px),
  pleine hauteur, liste scrollable, titres complets sur plusieurs lignes ; thème sombre.
- Tokens : fond `#0F1115`, surface `#171A21` (bordures `#222632` / `#262B36`), survol `#1C2029`,
  piste `#252A35`, texte `#E6E8EE` / `#8A90A0`, en cours `#F5A524`, fait `#22C55E`,
  accent `#3B82F6` ; rayons 14 / 10 / 8 / 6 px.
- **Thème clair** (`:root[data-theme=light]`, mêmes variables) : fond `#F5F6F8`, surface `#FFFFFF`
  (bordures `#E3E6EB` / `#D5DAE1`), texte `#151922` / `#5A6273`, en cours `#C27803` (titre de groupe
  `#9A5B00`), fait `#16A34A`, accent `#2563EB` ; contrastes ≥ 4,5:1 (texte) et ≥ 3:1 (icônes) sur
  blanc. Sélecteur Auto / Clair / Sombre dans le pied (Auto par défaut, suit
  `prefers-color-scheme` en direct) ; choix dans `localStorage` (`daylimiter.theme`) ; `data-theme`
  posé par un script en tête de page avant le premier rendu (pas de flash).
- Polices Inter + JetBrains Mono (woff2 embarqués, OFL). Icônes SVG inline.
- **Aujourd'hui** : en-tête (‹, date longue FR, « Aujourd'hui », › désactivé), carte score
  (44 px mono coloré, prévu, barre 0→120 avec repère 100 et triangle prévu, verdict, `done/total`),
  liste (cycle de statut, titre barré si fait, pastille points, croix au survol, double-clic =
  édition inline), ajout (titre + points + `+`), pied (état SSE + « mis à jour il y a Xs »).
- **Jour passé** : « Lecture seule » + cadenas, liste non interactive avec étiquette « reportée »,
  carte « 14 derniers jours » (histogramme, ligne 100, today en pointillé, tendance).
- Tâches groupées par statut : **En cours** (surlignées), **À faire**, **Fait** ; ordre du fichier
  conservé dans chaque groupe ; en-tête de groupe = nombre + total de points, cliquable pour
  replier ; état mémorisé dans `localStorage` (`daylimiter.collapsed`), « Fait » replié par défaut.
- **Plus tard** : flèche → sur chaque tâche ouverte du jour (reporter) ; › depuis aujourd'hui ouvre
  la vue « Plus tard » (`/#plus-tard`, pastille = nombre de tâches) avec ← (remettre sur
  aujourd'hui) et suppression.
- Jour affiché dans le hash (`/#2026-12-08`) ; sans hash : today.

## 10. Configuration & exploitation

| Variable | Défaut | Rôle |
|---|---|---|
| `DAYLIMITER_PORT` | `7420` | port d'écoute (`127.0.0.1` uniquement) |
| `DAYLIMITER_FILE` | `~/.local/share/daylimiter/tasks.json` | fichier de données |
| `RUST_LOG` | `info` (`rmcp=warn`) | niveau de log |

- Logs stdout → journald (sans couleurs hors terminal). Arrêt propre sur SIGTERM.
- Unit `contrib/daylimiter.service` : `Type=simple`, `ExecStart=%h/.cargo/bin/daylimiter`,
  `Restart=on-failure`, `RestartSec=2`, limite de redémarrages, `NoNewPrivileges`, `PrivateTmp`,
  `WantedBy=default.target`.
- `Makefile` : `install`, `uninstall`, `restart`, `logs`, `status`, `test`, `check`.
- Prérequis WSL : voir README (systemd, linger, fuseau, arrêt de la distro à vérifier).

## 11. Qualité

- `core` : rollover (trou de plusieurs jours), purge, score, tendance, validation, unicité des id,
  lecture seule, fichier invalide, persistance, échec d'écriture → mémoire inchangée.
- `server` : routes REST (succès + chaque code d'erreur) via `tower::ServiceExt::oneshot`, SSE,
  rollover de fond, Host étranger, MCP (appels directs + transport HTTP réel).
- Front : `node --test crates/server/assets/app.test.js` (couleur, verdict, barre).
- `cargo fmt --check` et `cargo clippy --all-targets -- -D warnings` propres.
