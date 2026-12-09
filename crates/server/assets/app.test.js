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
