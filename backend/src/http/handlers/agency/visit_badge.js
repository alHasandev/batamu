// Reserve 5 mm on each edge and 2 mm between adjacent cut lines.
function sheetLayout(width, height) {
  function fit(w, h) {
    const columns = Math.floor((w - 10 + 2) / (width + 2));
    const rows = Math.floor((h - 10 + 2) / (height + 2));
    return { w, h, columns, rows, capacity: columns * rows };
  }
  const portrait = fit(210, 297);
  const landscape = fit(297, 210);
  return landscape.capacity > portrait.capacity ? landscape : portrait;
}

function setupPreview() {
  const byId = id => document.getElementById(id);
  const batch = document.body.classList.contains("batch");
  const preview = byId("preview");
  const cards = Array.from(preview.children);
  const summary = byId("summary");
  const print = byId("print");
  const mm = n => n.toLocaleString("id-ID", { minimumFractionDigits: 2 });

  function update() {
    const size = byId("size").value;
    const custom = size === "custom";
    byId("custom").hidden = !custom;
    byId("direction").hidden = custom;
    let width = 85.6;
    let height = size === "iso" ? 53.98 : 54;
    if (custom) {
      width = byId("width").valueAsNumber;
      height = byId("height").valueAsNumber;
    } else if (byId("orientation").value === "portrait") {
      [width, height] = [height, width];
    }

    const sheet = sheetLayout(width, height);
    const invalid = custom && (!byId("width").validity.valid || !byId("height").validity.valid);
    print.disabled = preview.hidden = invalid || !sheet.capacity;
    summary.classList.toggle("error", print.disabled);
    if (print.disabled) {
      summary.textContent = invalid
        ? "Masukkan ukuran 40–287 mm dengan maksimal dua angka desimal."
        : "Kartu tidak muat di A4. Sisi pendek maksimal 200 mm, sisi panjang maksimal 287 mm.";
      return;
    }

    const portrait = height > width;
    const scale = portrait ? Math.min(width / 54, height / 85.6) : Math.min(width / 85.6, height / 54);
    preview.style.setProperty("--w", width + "mm");
    preview.style.setProperty("--h", height + "mm");
    preview.style.setProperty("--scale", scale);
    for (const card of cards) card.firstElementChild.classList.toggle("portrait", portrait);
    const orientation = sheet.w > sheet.h ? "landscape" : "portrait";
    const paper = batch ? "A4 " + orientation : width + "mm " + height + "mm";
    byId("paper").textContent = "@page { size:" + paper + "; margin:0 }";
    summary.textContent = mm(width) + " × " + mm(height) + " mm";
    if (!batch) return;

    preview.replaceChildren();
    for (let i = 0; i < cards.length; i += sheet.capacity) {
      const page = document.createElement("div");
      page.className = "sheet";
      // Allow for rounding of physical units in print engines.
      page.style.width = sheet.w - 1 + "mm";
      page.style.height = sheet.h - 1 + "mm";
      page.style.gridTemplateColumns = "repeat(" + sheet.columns + ", var(--w))";
      page.style.gridTemplateRows = "repeat(" + sheet.rows + ", var(--h))";
      page.append(...cards.slice(i, i + sheet.capacity));
      preview.append(page);
    }
    summary.textContent += " · A4 " + (orientation === "portrait" ? "tegak" : "mendatar")
      + " · " + sheet.columns + " × " + sheet.rows + " = " + sheet.capacity
      + " kartu per halaman · " + cards.length + " kartu pada " + preview.childElementCount + " halaman";
  }

  for (const id of ["size", "orientation", "width", "height"]) byId(id).addEventListener("input", update);
  print.addEventListener("click", () => window.print());
  update();
}

if (typeof document !== "undefined") setupPreview();
if (typeof module !== "undefined") module.exports = { sheetLayout };
