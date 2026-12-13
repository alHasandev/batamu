const test = require("node:test");
const assert = require("node:assert/strict");
const { sheetLayout } = require("../src/http/handlers/agency/visit_badge.js");

test("11 standard cards use two portrait A4 sheets", () => {
  for (const height of [53.98, 54]) {
    const layout = sheetLayout(85.6, height);
    assert.deepEqual(layout, { w: 210, h: 297, columns: 2, rows: 5, capacity: 10 });
    assert.equal(Math.ceil(11 / layout.capacity), 2);
  }
});

test("custom dimensions select the more efficient sheet orientation", () => {
  assert.deepEqual(sheetLayout(90, 60), { w: 297, h: 210, columns: 3, rows: 3, capacity: 9 });
  assert.equal(sheetLayout(70, 100).capacity, 4);
  assert.equal(sheetLayout(53.98, 85.6).capacity, 10);
});

test("margins and gaps are reserved at exact fit boundaries", () => {
  assert.equal(sheetLayout(200, 287).capacity, 1);
  assert.equal(sheetLayout(200.01, 287).capacity, 0);
  assert.equal(sheetLayout(99, 287).capacity, 2);
  assert.equal(sheetLayout(99.01, 287).capacity, 1);
});
