// Daylimiter — interface (JS vanilla, aucune dépendance).
'use strict';

(() => {
  const BUDGET = 100;
  const TOLERANCE = 5;
  const BAR_SCALE = 120; // pleine largeur de la barre
  const CHART_MAX = 140; // hauteur max de l'histogramme
  const ERROR_MS = 5000;

  // ---------------------------------------------------------------- pur

  // Paliers HSL : 0 bleu → 100 vert → 120 rouge (via jaune/orange).
  // En clair, paliers assombris pour rester lisibles sur fond blanc.
  const STOPS_BY_THEME = {
    dark: [
      [0, [217, 91, 60]],
      [100, [142, 71, 45]],
      [120, [0, 84, 60]],
    ],
    light: [
      [0, [217, 91, 48]],
      [100, [142, 71, 33]],
      [120, [0, 74, 48]],
    ],
  };

  /** Couleur du score, interpolée linéairement en HSL entre deux paliers. */
  function scoreColor(score, theme = 'dark') {
    const STOPS = STOPS_BY_THEME[theme] || STOPS_BY_THEME.dark;
    const s = Math.max(0, score);
    if (s >= STOPS[STOPS.length - 1][0]) return hsl(STOPS[STOPS.length - 1][1]);
    const i = STOPS.findIndex(([at], k) => s >= at && s < STOPS[k + 1][0]);
    const [a, ca] = STOPS[i];
    const [b, cb] = STOPS[i + 1];
    const t = (s - a) / (b - a);
    return hsl(ca.map((v, k) => v + (cb[k] - v) * t));
  }

  function hsl([h, s, l]) {
    const r = (x) => Math.round(x * 10) / 10;
    return `hsl(${r(h)}, ${r(s)}%, ${r(l)}%)`;
  }

  /** Ligne de verdict sous la barre (tolérance ±5). */
  function verdictText(score) {
    const d = score - BUDGET;
    if (d === 0) return 'Pile 100 · chiffrage juste';
    if (d < 0) return `Reste ${-d} pts` + (-d <= TOLERANCE ? ' · chiffrage juste' : '');
    return `+${d} · ` + (d <= TOLERANCE ? 'chiffrage juste' : 'vu trop court');
  }

  /** Position (%) sur la barre 0 → 120. */
  function barPct(value) {
    return (Math.min(Math.max(value, 0), BAR_SCALE) / BAR_SCALE) * 100;
  }

  function ago(ms) {
    const s = Math.max(0, Math.round(ms / 1000));
    if (s < 60) return `il y a ${s} s`;
    if (s < 3600) return `il y a ${Math.floor(s / 60)} min`;
    return `il y a ${Math.floor(s / 3600)} h`;
  }

  const NEXT = { todo: 'doing', doing: 'done', done: 'todo' };
  const LABEL = { todo: 'À faire', doing: 'En cours', done: 'Fait' };
  const GROUPS = ['doing', 'todo', 'done']; // ordre d'affichage

  /** Regroupe par statut (ordre du fichier conservé dans chaque groupe). */
  function groupTasks(tasks) {
    return GROUPS.map((status) => {
      const items = tasks.filter((t) => t.status === status);
      return { status, items, points: items.reduce((n, t) => n + t.points, 0) };
    });
  }

  /** Thème effectif : `auto` suit le système. */
  function resolveTheme(mode, systemPrefersLight) {
    if (mode === 'light' || mode === 'dark') return mode;
    return systemPrefersLight ? 'light' : 'dark';
  }

  const lib = { scoreColor, verdictText, barPct, ago, groupTasks, resolveTheme };
  if (typeof module === 'object' && module.exports) module.exports = lib;
  if (typeof document === 'undefined') return;

  // ---------------------------------------------------------------- DOM

  const $ = (id) => document.getElementById(id);
  const el = {
    app: document.querySelector('.app'),
    scoreCard: document.querySelector('.score-card'),
    prev: $('prev'), next: $('next'),
    title: $('day-title'), sub: $('day-sub'),
    score: $('score'), planned: $('planned'),
    bar: $('bar'), barFill: $('bar-fill'), barPlanned: $('bar-planned'),
    verdict: $('verdict'), count: $('count'),
    tasks: $('tasks'),
    add: $('add'), newTitle: $('new-title'), newPoints: $('new-points'), addBtn: $('add-btn'),
    history: $('history'), trend: $('trend'), chart: $('chart'),
    foot: document.querySelector('.foot'), dot: $('dot'), status: $('status'),
    themeSwitch: $('theme-switch'),
  };

  const ICON = {
    todo: '<svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="8" fill="none" stroke="var(--icon)" stroke-width="2"/></svg>',
    doing: '<svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="8" fill="none" stroke="var(--doing)" stroke-width="2"/><path d="M10 2 A8 8 0 0 1 10 18 Z" fill="var(--doing)"/></svg>',
    done: '<svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="9" fill="var(--done)"/><path d="M6 10.5l2.6 2.5L14 7.5" fill="none" stroke="var(--on-done)" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    doneDim: '<svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="9" fill="var(--done)" opacity="0.7"/><path d="M6 10.5l2.6 2.5L14 7.5" fill="none" stroke="var(--on-done)" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    del: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg>',
    chevron: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>',
    defer: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"/></svg>',
    restore: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M19 12H5M11 6l-6 6 6 6"/></svg>',
    lock: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 018 0v4"/></svg>',
  };

  /** Création d'élément ; le texte passe toujours par des nœuds texte. */
  function h(tag, props = {}, ...children) {
    const n = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) {
      if (v == null || v === false) continue;
      if (k === 'class') n.className = v;
      else if (k === 'icon') n.innerHTML = v; // constantes ICON uniquement
      else if (k === 'style') Object.assign(n.style, v);
      else if (k.startsWith('on')) n.addEventListener(k.slice(2), v);
      else n.setAttribute(k, v === true ? '' : String(v));
    }
    for (const c of children.flat()) if (c != null) n.append(c);
    return n;
  }

  // ---------------------------------------------------------------- dates

  const isDate = (s) => /^\d{4}-\d{2}-\d{2}$/.test(s);
  const toDate = (s) => {
    const [y, m, d] = s.split('-').map(Number);
    return new Date(y, m - 1, d);
  };
  const LONG = new Intl.DateTimeFormat('fr-FR', { weekday: 'long', day: 'numeric', month: 'long' });
  const NARROW = new Intl.DateTimeFormat('fr-FR', { weekday: 'narrow' });
  const longDate = (s) => {
    const t = LONG.format(toDate(s));
    return t.charAt(0).toUpperCase() + t.slice(1);
  };

  // ---------------------------------------------------------------- état

  const state = {
    overview: null,
    day: null,
    later: null, // file « plus tard » si affichée, sinon null
    editing: false,
    connected: false,
    lastUpdate: null,
    error: null, // { message, until }
  };

  // Groupes repliés, mémorisés dans le navigateur (« Fait » replié par défaut).
  const COLLAPSE_KEY = 'daylimiter.collapsed';
  const collapsed = (() => {
    try {
      const v = JSON.parse(localStorage.getItem(COLLAPSE_KEY));
      if (v && typeof v === 'object') return v;
    } catch (_) { /* stockage indisponible */ }
    return { done: true };
  })();
  function toggleGroup(status) {
    collapsed[status] = !collapsed[status];
    try { localStorage.setItem(COLLAPSE_KEY, JSON.stringify(collapsed)); } catch (_) { /* idem */ }
    renderTasks(state.day.date === state.overview.today);
  }

  // Thème : auto | light | dark, mémorisé ; data-theme déjà posé par le script de tête.
  const THEME_KEY = 'daylimiter.theme';
  const systemLight = window.matchMedia('(prefers-color-scheme: light)');
  const theme = {
    mode: (() => {
      try {
        const v = localStorage.getItem(THEME_KEY);
        if (v === 'light' || v === 'dark') return v;
      } catch (_) { /* stockage indisponible */ }
      return 'auto';
    })(),
    current: 'dark',
  };
  function applyTheme() {
    theme.current = resolveTheme(theme.mode, systemLight.matches);
    document.documentElement.dataset.theme = theme.current;
    for (const b of el.themeSwitch.querySelectorAll('button')) {
      b.setAttribute('aria-checked', String(b.dataset.mode === theme.mode));
    }
    render();
  }
  function setTheme(mode) {
    theme.mode = mode;
    try {
      if (mode === 'auto') localStorage.removeItem(THEME_KEY);
      else localStorage.setItem(THEME_KEY, mode);
    } catch (_) { /* idem */ }
    applyTheme();
  }

  const LATER_HASH = 'plus-tard';
  const isLaterHash = () => location.hash.slice(1) === LATER_HASH;

  const hashDate = () => {
    const s = decodeURIComponent(location.hash.slice(1));
    return isDate(s) ? s : null;
  };

  // ---------------------------------------------------------------- API

  async function api(method, path, body) {
    const res = await fetch(path, {
      method,
      headers: body ? { 'content-type': 'application/json' } : {},
      body: body ? JSON.stringify(body) : undefined,
    });
    if (res.status === 204) return null;
    const data = await res.json().catch(() => null);
    if (!res.ok) {
      const err = new Error((data && data.message) || `HTTP ${res.status}`);
      err.code = data && data.error;
      throw err;
    }
    return data;
  }

  let inflight = null;
  let queued = false;

  /** Recharge la vue d'ensemble et le jour affiché ; appels coalescés. */
  async function refresh() {
    if (inflight) {
      queued = true;
      return inflight;
    }
    inflight = (async () => {
      try {
        const overview = await api('GET', '/api/days');
        if (isLaterHash()) {
          const later = await api('GET', '/api/later');
          const day = await api('GET', `/api/days/${overview.today}`);
          Object.assign(state, { overview, day, later, lastUpdate: Date.now() });
          render();
          return;
        }
        state.later = null;
        const wanted = hashDate();
        const known = wanted && overview.days.some((d) => d.date === wanted);
        if (wanted && !known) {
          history.replaceState(null, '', location.pathname);
          showError(`aucune donnée pour le ${wanted}`);
        }
        const date = known ? wanted : overview.today;
        const day = await api('GET', `/api/days/${date}`);
        state.overview = overview;
        state.day = day;
        state.lastUpdate = Date.now();
        render();
      } catch (e) {
        showError(e.message);
      }
    })();
    await inflight;
    inflight = null;
    if (queued) {
      queued = false;
      await refresh();
    }
  }

  async function mutate(method, path, body) {
    try {
      await api(method, path, body);
    } catch (e) {
      showError(e.message);
    }
    await refresh();
  }

  function showError(message) {
    state.error = { message, until: Date.now() + ERROR_MS };
    renderFooter();
  }

  function navigate(date) {
    const today = state.overview && state.overview.today;
    history.pushState(null, '', date === today ? location.pathname : `#${date}`);
    refresh();
  }

  function showLater() {
    history.pushState(null, '', `#${LATER_HASH}`);
    refresh();
  }

  // ---------------------------------------------------------------- rendu

  function render() {
    const { overview, day } = state;
    if (!overview || !day) return;
    if (state.later) {
      renderLater();
      return;
    }
    const isToday = day.date === overview.today;
    el.app.classList.toggle('today', isToday);
    el.app.classList.toggle('past', !isToday);
    el.app.classList.remove('later');
    el.scoreCard.hidden = false;

    renderHeader(isToday);
    renderScore();
    if (!state.editing) renderTasks(isToday);
    el.add.hidden = !isToday;
    el.history.hidden = isToday;
    if (!isToday) renderChart();
    renderFooter();
  }

  function renderHeader(isToday) {
    const { overview, day } = state;
    el.title.textContent = longDate(day.date);
    el.sub.replaceChildren();
    if (isToday) {
      el.sub.textContent = "Aujourd'hui";
    } else {
      el.sub.append(h('span', { icon: ICON.lock }), 'Lecture seule');
    }
    const dates = overview.days.map((d) => d.date);
    const i = dates.indexOf(day.date);
    el.prev.disabled = i <= 0;
    el.prev.setAttribute('aria-label', 'Jour précédent');
    // Depuis aujourd'hui, › ouvre la file « plus tard ».
    el.next.disabled = !isToday && (i < 0 || i >= dates.length - 1);
    el.next.setAttribute('aria-label', isToday ? `Plus tard (${overview.later} tâches)` : 'Jour suivant');
    el.next.dataset.count = isToday && overview.later > 0 ? overview.later : '';
    document.title = isToday ? `${day.score} / 100 · Daylimiter` : `${longDate(day.date)} · Daylimiter`;
  }

  function renderScore() {
    const { day } = state;
    const color = scoreColor(day.score, theme.current);
    el.score.textContent = day.score;
    el.score.style.color = color;
    el.planned.textContent = day.planned;
    el.barFill.style.width = `${barPct(day.score)}%`;
    el.barFill.style.backgroundColor = color;
    el.barPlanned.style.left = `${barPct(day.planned)}%`;
    el.bar.setAttribute('aria-label', `Score ${day.score} sur 100, prévu ${day.planned}`);
    el.verdict.textContent = verdictText(day.score);
    const done = day.tasks.filter((t) => t.status === 'done').length;
    el.count.textContent = `${done}/${day.tasks.length} tâches`;
  }

  function renderTasks(isToday) {
    const { tasks } = state.day;
    if (tasks.length === 0) {
      el.tasks.replaceChildren(
        h('p', { class: 'empty' }, isToday ? 'Aucune tâche pour l’instant.' : 'Aucune tâche ce jour-là.'),
      );
      return;
    }
    const groups = groupTasks(tasks).filter((g) => g.items.length > 0);
    el.tasks.replaceChildren(...groups.map((g) => {
      const open = !collapsed[g.status];
      const listId = `group-${g.status}`;
      return h('section', { class: `group group-${g.status}${open ? '' : ' collapsed'}` },
        h('h2', { class: 'group-title' },
          h('button', {
            class: 'group-head', type: 'button',
            'aria-expanded': String(open), 'aria-controls': listId,
            onclick: () => toggleGroup(g.status),
          },
            h('span', { class: 'chevron', icon: ICON.chevron }),
            h('span', { class: 'group-name' }, LABEL[g.status]),
            h('span', { class: 'group-meta mono' }, `${g.items.length} · ${g.points} pts`),
          ),
        ),
        h('ul', { class: 'group-list', id: listId, hidden: !open },
          ...g.items.map((t) => (isToday ? todayRow(t) : pastRow(t)))),
      );
    }));
  }

  function todayRow(t) {
    const title = h('span', {
      class: 'task-title', title: `${t.title} (double-clic pour modifier)`, tabindex: 0,
    }, t.title);
    const pill = h('span', {
      class: 'pill', title: 'Points (double-clic pour modifier)', tabindex: 0,
    }, String(t.points));
    for (const [node, field] of [[title, 'title'], [pill, 'points']]) {
      node.addEventListener('dblclick', () => startEdit(t, field, node));
      node.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' || e.key === 'F2') {
          e.preventDefault();
          startEdit(t, field, node);
        }
      });
    }
    return h('li', { class: `row is-${t.status}` },
      h('button', {
        class: 'status-btn', type: 'button', icon: ICON[t.status],
        'aria-label': `${LABEL[t.status]} — passer à « ${LABEL[NEXT[t.status]]} »`,
        onclick: () => mutate('PATCH', `/api/tasks/${t.id}`, { status: NEXT[t.status] }),
      }),
      title,
      pill,
      t.status === 'done' ? h('span', { class: 'move-spacer' }) : h('button', {
        class: 'move-btn', type: 'button', icon: ICON.defer,
        title: 'Reporter à plus tard',
        'aria-label': `Reporter « ${t.title} » à plus tard`,
        onclick: () => mutate('POST', `/api/tasks/${t.id}/defer`),
      }),
      h('button', {
        class: 'del', type: 'button', icon: ICON.del, 'aria-label': `Supprimer « ${t.title} »`,
        onclick: () => mutate('DELETE', `/api/tasks/${t.id}`),
      }),
    );
  }

  // ---------------------------------------------------------------- plus tard

  function renderLater() {
    const { tasks, planned } = state.later;
    el.app.classList.remove('today', 'past');
    el.app.classList.add('later');
    el.title.textContent = 'Plus tard';
    el.sub.textContent = 'Revient sur la journée au prochain jour';
    el.prev.disabled = false;
    el.prev.setAttribute('aria-label', "Retour à aujourd'hui");
    el.next.disabled = true;
    el.next.dataset.count = '';
    el.next.setAttribute('aria-label', 'Jour suivant');
    document.title = 'Plus tard · Daylimiter';
    el.scoreCard.hidden = true;
    el.add.hidden = true;
    el.history.hidden = true;
    if (!state.editing) {
      el.tasks.replaceChildren(tasks.length === 0
        ? h('p', { class: 'empty' }, 'Rien de reporté. La flèche → sur une tâche du jour la met ici.')
        : h('section', { class: 'group' },
          h('h2', { class: 'group-title' },
            h('span', { class: 'group-head static' },
              h('span', { class: 'group-name' }, 'Reportées'),
              h('span', { class: 'group-meta mono' }, `${tasks.length} · ${planned} pts`))),
          h('ul', { class: 'group-list' }, ...tasks.map(laterRow))));
    }
    renderFooter();
  }

  function laterRow(t) {
    return h('li', { class: 'row is-todo' },
      h('button', {
        class: 'move-btn', type: 'button', icon: ICON.restore,
        title: "Remettre sur aujourd'hui",
        'aria-label': `Remettre « ${t.title} » sur aujourd'hui`,
        onclick: () => mutate('POST', `/api/tasks/${t.id}/restore`),
      }),
      h('span', { class: 'task-title', title: t.title }, t.title),
      h('span', { class: 'pill' }, String(t.points)),
      h('button', {
        class: 'del', type: 'button', icon: ICON.del, 'aria-label': `Supprimer « ${t.title} »`,
        onclick: () => mutate('DELETE', `/api/tasks/${t.id}`),
      }),
    );
  }

  function pastRow(t) {
    const done = t.status === 'done';
    return h('li', { class: `row ${done ? 'is-done' : 'is-open'}` },
      h('span', { class: 'status-icon', icon: done ? ICON.doneDim : ICON.todo }),
      h('span', { class: 'task-title', title: t.title }, t.title),
      done ? null : h('span', { class: 'carried' }, 'reportée'),
      h('span', { class: 'pill' }, String(t.points)),
    );
  }

  /** Édition inline : Entrée valide, Échap (ou perte du focus) annule. */
  function startEdit(task, field, node) {
    if (state.editing) return;
    state.editing = true;
    const isPoints = field === 'points';
    // Titre : textarea auto-dimensionnée pour voir le texte complet en édition.
    const input = h(isPoints ? 'input' : 'textarea', {
      class: isPoints ? 'edit mono' : 'edit',
      type: isPoints ? 'number' : null,
      rows: isPoints ? null : 1,
      maxlength: isPoints ? null : 300,
      min: isPoints ? 1 : null,
      step: isPoints ? 1 : null,
      inputmode: isPoints ? 'numeric' : null,
      'aria-label': isPoints ? 'Points' : 'Titre de la tâche',
    });
    input.value = task[field];
    const fit = () => {
      if (isPoints) return;
      input.style.height = 'auto';
      input.style.height = `${input.scrollHeight + 2}px`;
    };
    input.addEventListener('input', fit);
    node.replaceWith(input);
    fit();
    input.focus();
    input.select();

    let closed = false;
    const close = async (commit) => {
      if (closed) return;
      closed = true;
      state.editing = false;
      const raw = input.value.trim();
      if (commit) {
        const value = isPoints ? Number(raw) : raw;
        if (isPoints && !(Number.isInteger(value) && value > 0)) {
          showError('points invalides : un entier strictement positif est requis');
        } else if (value !== task[field]) {
          await mutate('PATCH', `/api/tasks/${task.id}`, { [field]: value });
          return;
        }
      }
      render();
    };
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') { e.preventDefault(); close(true); }
      if (e.key === 'Escape') { e.preventDefault(); close(false); }
    });
    input.addEventListener('blur', () => close(false));
  }

  function renderChart() {
    const { overview, day } = state;
    const { avg_gap: gap, on_target: ok, total } = overview.trend;
    el.trend.replaceChildren(
      'écart moyen ', h('span', { class: 'mono' }, gap == null ? '—' : `±${gap}`),
      ' · ', h('span', { class: 'mono' }, `${ok}/${total}`), ' jours à ±5',
    );

    const height = el.chart.clientHeight || 124;
    const labelSpace = 16; // libellé 12 px + espacement 4 px
    const barArea = height - labelSpace;
    const y100 = labelSpace + (BUDGET / CHART_MAX) * barArea;

    el.chart.replaceChildren(
      h('div', { class: 'chart-line', style: { bottom: `${y100}px` } }),
      h('span', { class: 'chart-line-label', style: { bottom: `${y100 + 3}px` } }, '100'),
      ...overview.days.map((d) => {
        const live = d.date === overview.today;
        const color = scoreColor(d.score, theme.current);
        const barH = Math.max(2, Math.round((Math.min(d.score, CHART_MAX) / CHART_MAX) * barArea));
        return h('button', {
          type: 'button',
          class: `chart-day${d.date === day.date ? ' selected' : ''}${live ? ' live' : ''}`,
          'aria-label': `${longDate(d.date)} : ${d.score} points${live ? ' (en cours)' : ''}`,
          'aria-current': d.date === day.date ? 'date' : null,
          onclick: () => navigate(d.date),
        },
          h('span', {
            class: 'chart-bar',
            style: {
              height: `${barH}px`,
              background: live ? 'transparent' : color,
              border: live ? `1.5px dashed ${color}` : '0',
            },
          }),
          h('span', { class: 'chart-label' }, NARROW.format(toDate(d.date))),
        );
      }),
    );
  }

  function renderFooter() {
    const err = state.error && Date.now() < state.error.until ? state.error : null;
    el.foot.classList.toggle('error', Boolean(err));
    el.dot.classList.toggle('ok', state.connected && !err);
    if (err) {
      el.status.textContent = err.message;
    } else if (!state.connected) {
      el.status.textContent = 'déconnecté · reconnexion…';
    } else {
      el.status.textContent = state.lastUpdate
        ? `tasks.json · mis à jour ${ago(Date.now() - state.lastUpdate)}`
        : 'tasks.json';
    }
  }

  // ---------------------------------------------------------------- ajout

  function addValues() {
    const title = el.newTitle.value.trim();
    const points = Number(el.newPoints.value);
    return { title, points, valid: title !== '' && Number.isInteger(points) && points > 0 };
  }

  el.add.addEventListener('input', () => {
    el.addBtn.disabled = !addValues().valid;
  });

  el.add.addEventListener('submit', async (e) => {
    e.preventDefault();
    const { title, points, valid } = addValues();
    if (!valid) return;
    el.addBtn.disabled = true;
    try {
      await api('POST', '/api/tasks', { title, points });
      el.newTitle.value = '';
      el.newPoints.value = '';
      el.newTitle.focus();
    } catch (err) {
      showError(err.message);
      el.addBtn.disabled = false;
    }
    await refresh();
  });

  // ---------------------------------------------------------------- navigation

  el.prev.addEventListener('click', () => {
    if (state.later) {
      navigate(state.overview.today);
      return;
    }
    const dates = state.overview.days.map((d) => d.date);
    const i = dates.indexOf(state.day.date);
    if (i > 0) navigate(dates[i - 1]);
  });
  el.next.addEventListener('click', () => {
    if (!state.later && state.day.date === state.overview.today) {
      showLater();
      return;
    }
    const dates = state.overview.days.map((d) => d.date);
    const i = dates.indexOf(state.day.date);
    if (i >= 0 && i < dates.length - 1) navigate(dates[i + 1]);
  });
  window.addEventListener('popstate', () => refresh());
  window.addEventListener('hashchange', () => refresh());

  // ---------------------------------------------------------------- temps réel

  function connect() {
    const es = new EventSource('/api/events');
    es.addEventListener('open', () => {
      state.connected = true;
      refresh(); // rattrape les événements manqués pendant la coupure
    });
    es.addEventListener('changed', () => refresh());
    es.addEventListener('error', () => {
      state.connected = false;
      renderFooter();
    });
  }

  el.themeSwitch.addEventListener('click', (e) => {
    const b = e.target.closest('button[data-mode]');
    if (b) setTheme(b.dataset.mode);
  });
  systemLight.addEventListener('change', () => {
    if (theme.mode === 'auto') applyTheme();
  });
  applyTheme();

  setInterval(renderFooter, 1000);
  connect();
  refresh();
})();
