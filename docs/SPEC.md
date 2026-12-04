# SPEC — Daylimiter (V0)

> Application perso de suivi de tâches quotidiennes, pondérées en points.

## 0. Décisions (arbitrages post-spec)

- **Nommage** : workspace `daylimiter`, crates `daylimiter-core` / `daylimiter-gui` / `daylimiter-mcp`,
  binaires `daylimiter.exe` / `daylimiter-mcp.exe`, variable `DAYLIMITER_FILE`,
  fichier `%APPDATA%\daylimiter\tasks.json`.
- **Rollover au lancement GUI** : conservé tel quel (un jour ouvert le week-end compte dans les stats, assumé).
- **Tâches reportées** : mêmes points ; points/titre/statut modifiables à tout moment, aucun verrouillage.
- **Frontière du jour** : minuit local.
- **Rétention** : 14 jours **calendaires** (today inclus).
- **Verdict** : même tolérance ±5 que la tendance (`95..=105` = chiffrage juste).
- **GUI** : détecte le changement de date pendant l'exécution.
- **Lock** : `std::fs::File::try_lock` (std ≥ 1.89) plutôt que `fd-lock`/`fs4`.
- **Rename** : retry court sur `PermissionDenied` (antivirus/indexeur Windows), sous lock.

## 1. Objectif

Mesurer la qualité de mon chiffrage au quotidien.

- Budget fixe : **100 points / jour** = ma capacité de travail d'une journée.
- Chaque tâche est chiffrée en points (fraction de ma journée, pas des story points).
- **Score du jour** = somme des points des tâches `done` du jour.
- Lecture du score : `< 95` vu trop large · `95..=105` chiffrage juste (objectif : 100) · `> 105` vu trop court.
- Une IA (Claude Code en priorité, tout client MCP) met à jour les tâches via un serveur MCP.

## 2. Périmètre

### V0
- Application desktop **Windows**, Rust + **egui/eframe**.
- Serveur **MCP** (stdio).
- Stockage dans un **fichier JSON local unique**.

### Hors V0
- Widget barre des tâches / tray.
- Build Linux (code portable : aucune API spécifique Windows, chemins via `dirs`).
- Synchronisation multi-machines.
- Thème clair, réordonnancement des tâches.

## 3. Architecture

```
daylimiter/
├── Cargo.toml          # workspace
├── crates/
│   ├── core/           # modèle, règles métier, stockage, lock
│   ├── gui/            # binaire daylimiter.exe (eframe)
│   └── mcp/            # binaire daylimiter-mcp.exe (rmcp, stdio)
```

- `core` est la **seule** couche qui lit/écrit le fichier.
- Le fichier est la source de vérité. La GUI n'a pas besoin de tourner pour que l'IA écrive.
- Les deux binaires peuvent écrire en même temps → §5.

## 4. Modèle de données

### Emplacement
- Par défaut : `%APPDATA%\daylimiter\tasks.json` (`dirs::config_dir()`).
- Surchargeable par `DAYLIMITER_FILE`.
- Lock : `tasks.json.lock` dans le même dossier.

### Format

```json
{
  "version": 1,
  "days": {
    "2026-12-04": {
      "tasks": [
        { "id": "p81xq0", "title": "Migration pipeline CI", "points": 40, "status": "doing" },
        { "id": "a7mm3c", "title": "Doc runbook", "points": 15, "status": "todo" }
      ]
    }
  }
}
```

### Règles
- `days` : `BTreeMap<NaiveDate, Day>`, clé `YYYY-MM-DD`, **date locale**.
- `id` : 6 caractères `[a-z0-9]`, unique dans tout le fichier, stable.
- `title` : non vide, trimé.
- `points` : entier **> 0, obligatoire**, pas de borne max.
- `status` : `todo` | `doing` | `done`.
- Ordre du tableau = ordre d'affichage.
- `version` : refuser un fichier de version inconnue.

## 5. Stockage & concurrence

Toute écriture, dans `core` :

1. Lock exclusif sur `tasks.json.lock` — retry 50 ms, **timeout 2 s** → erreur explicite.
2. Relire `tasks.json` depuis le disque.
3. Rollover si nécessaire (§6.1).
4. Modification demandée (si elle échoue : rien n'est écrit).
5. Purge (§6.2).
6. Écriture `tasks.json.tmp` → `fsync` → `rename` (atomique).
7. Relâcher le lock.

- Lecture seule : sans lock.
- Fichier illisible / JSON invalide : jamais écrasé, erreur remontée ; la GUI garde le dernier état valide.
- Fichier absent : créé au premier write.

## 6. Règles métier

### 6.1 Rollover
Au début de toute écriture et au lancement de la GUI, si `today` n'existe pas :
1. Créer `today`.
2. Prendre le **jour existant le plus récent** avant `today`.
3. Y copier ses tâches `todo`/`doing` avec **nouvel id**, mêmes titre / points / statut.
4. Bloc d'origine inchangé.

### 6.2 Rétention
14 derniers jours calendaires (today inclus), purge à chaque écriture.

### 6.3 Score & couleur
- `score = Σ points done`, `planned = Σ points`.
- Dégradé continu **interpolé en HSL** :
  0 → `hsl(217, 91%, 60%)` · 100 → `hsl(142, 71%, 45%)` · ≥120 → `hsl(0, 84%, 60%)` (via jaune/orange).
- `score_color(score) -> Color32` dans `gui`, testée (0, 50, 100, 110, 120, 150).

### 6.4 Jours passés
Lecture seule (GUI et MCP). Seul `today` est modifiable.

### 6.5 Tendance 14 jours
Sur les jours terminés (hors `today`) :
- `ecart_moyen = round(moyenne(|score - 100|))`.
- `jours_justes = #{ |score - 100| <= 5 }`, affiché `n / total`.

## 7. GUI

Maquette : https://claude.ai/artifact/MgQ1u1BXxcTgUeToWgAWAN (« Aujourd'hui » et « Jour passé »).

### Fenêtre
440 × 760 par défaut, redimensionnable en hauteur (liste scrollable). Thème sombre uniquement.

### Tokens visuels
| Rôle | Valeur |
|---|---|
| Fond | `#0F1115` |
| Surface (cartes, inputs) | `#171A21`, bordure `#222632` / `#262B36` |
| Survol ligne, pastille points | `#1C2029`, bordure pastille `#2A2F3B` |
| Piste de la barre | `#252A35` |
| Texte principal | `#E6E8EE` |
| Texte secondaire | `#8A90A0` (aussi tâches faites) |
| Statut « en cours » | `#F5A524` |
| Statut « fait » | `#22C55E` |
| Accent | `#3B82F6` |
| Rayons | cartes 14, inputs/boutons 10, lignes 8, pastilles 6 px |

Polices embarquées (OFL) : **Inter** (texte), **JetBrains Mono** (chiffres). Pas d'emoji, icônes au painter.

### Vue « Aujourd'hui »
1. **En-tête** : `‹`, date longue FR + « Aujourd'hui », `›` (désactivé sur today).
2. **Carte score** : score 44 px mono gras couleur §6.3 + `/ 100` ; à droite « prévu » + `planned`.
   Barre 0→120, remplissage `min(score,120)/120`, trait à 100, triangle à `min(planned,120)/120`.
   Verdict : `Reste N pts` (< 95) · `Pile 100 · chiffrage juste` (= 100) · `±N · chiffrage juste` (95..=105) ·
   `+N · vu trop court` (> 105). À droite `done/total tâches`.
3. **Liste** : icône statut cliquable (cycle), titre tronqué (done : secondaire + barré), pastille points,
   croix au survol ; double-clic titre/points → édition inline (Entrée / Échap).
4. **Ajout** : « Nouvelle tâche… » + points (64 px, mono) + `+` (désactivé si titre vide ou points ≤ 0) ; Entrée = ajouter.
5. **Pied** : pastille état + `tasks.json · rechargé il y a Xs`, ou message d'erreur.

### Vue « Jour passé »
- Sous-titre « Lecture seule » + cadenas ; `›` actif.
- Carte score figée ; liste non interactive ; tâches non faites étiquetées « reportée » (bordure pointillée).
- Carte « 14 derniers jours » : histogramme (une barre par jour existant, couleur §6.3 opacité réduite,
  ligne à 100) ; jour affiché en opacité pleine ; `today` en contour pointillé.
  En-tête : `écart moyen ±N · n/total jours à ±5`.

### Comportement
- Rechargement à chaud : `notify` sur le **dossier** (debounce ~200 ms) → reload + repaint.
- Changement de date détecté en cours d'exécution → rollover.

## 8. Serveur MCP

`daylimiter-mcp.exe`, crate `rmcp`, stdio. Écritures sur `today` uniquement.

| Tool | Paramètres | Retour |
|---|---|---|
| `list_tasks` | `date?` (défaut today) | tâches + `score` + `planned` |
| `add_task` | `title`, `points` (>0), `status?` (défaut `todo`) | tâche créée |
| `update_task` | `id`, `title?`, `points?`, `status?` | tâche mise à jour |
| `delete_task` | `id` | ok |
| `list_days` | — | dates avec `score` / `planned` |

Erreurs explicites : id inconnu, id d'un jour passé, points invalides, lock timeout, fichier invalide.

```
claude mcp add daylimiter -- C:\chemin\vers\daylimiter-mcp.exe
```

## 9. Qualité

- Tests `core` : rollover (trou de plusieurs jours), purge, score, tendance, validation, id unique, concurrence.
- Test `gui` : `score_color`.
- `cargo clippy --all-targets -- -D warnings` et `cargo fmt --check` propres.
- Horloge injectée : toute l'API `core` prend `today: NaiveDate`.
