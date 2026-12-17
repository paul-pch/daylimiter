// Tests des fonctions pures de app.js : `node --test crates/server/assets/`
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const { scoreColor, verdictText, barPct } = require('./app.js');

test('scoreColor : paliers et interpolation HSL', () => {
  assert.strictEqual(scoreColor(0), 'hsl(217, 91%, 60%)');
  assert.strictEqual(scoreColor(50), 'hsl(179.5, 81%, 52.5%)');
  assert.strictEqual(scoreColor(100), 'hsl(142, 71%, 45%)');
  assert.strictEqual(scoreColor(110), 'hsl(71, 77.5%, 52.5%)');
  assert.strictEqual(scoreColor(120), 'hsl(0, 84%, 60%)');
  assert.strictEqual(scoreColor(150), 'hsl(0, 84%, 60%)');
});

test('verdictText : tolérance ±5', () => {
  assert.strictEqual(verdictText(40), 'Reste 60 pts');
  assert.strictEqual(verdictText(97), 'Reste 3 pts · chiffrage juste');
  assert.strictEqual(verdictText(100), 'Pile 100 · chiffrage juste');
  assert.strictEqual(verdictText(104), '+4 · chiffrage juste');
  assert.strictEqual(verdictText(112), '+12 · vu trop court');
});

test('barPct : échelle 0 → 120', () => {
  assert.strictEqual(barPct(0), 0);
  assert.strictEqual(barPct(60), 50);
  assert.strictEqual(barPct(200), 100);
});

test('groupTasks : en cours, à faire, fait ; ordre conservé', () => {
  const { groupTasks } = require('./app.js');
  const t = (id, status, points) => ({ id, status, points });
  const groups = groupTasks([t('a', 'todo', 5), t('b', 'done', 10), t('c', 'doing', 20), t('d', 'todo', 3)]);
  assert.deepStrictEqual(groups.map((g) => g.status), ['doing', 'todo', 'done']);
  assert.deepStrictEqual(groups[1].items.map((x) => x.id), ['a', 'd']);
  assert.deepStrictEqual(groups.map((g) => g.points), [20, 8, 10]);
});

test('scoreColor : paliers assombris en thème clair', () => {
  assert.strictEqual(scoreColor(0, 'light'), 'hsl(217, 91%, 48%)');
  assert.strictEqual(scoreColor(100, 'light'), 'hsl(142, 71%, 33%)');
  assert.strictEqual(scoreColor(150, 'light'), 'hsl(0, 74%, 48%)');
  assert.strictEqual(scoreColor(50), scoreColor(50, 'dark'));
});

test('resolveTheme : auto suit le système', () => {
  const { resolveTheme } = require('./app.js');
  assert.strictEqual(resolveTheme('auto', true), 'light');
  assert.strictEqual(resolveTheme('auto', false), 'dark');
  assert.strictEqual(resolveTheme('dark', true), 'dark');
  assert.strictEqual(resolveTheme('light', false), 'light');
});
