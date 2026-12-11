import { Picker } from "nsh";

export interface ParsedQrPayload {
  visitCode: string;
  trackingToken: string | null;
}

const VISIT_CODE_RE = /(VST-\d{8}-[A-Z0-9]{4,16})/i;
const PREFIX_RE = /^PORTAL-TAMU:(VST-[A-Z0-9-]+)$/i;

/** Normalize raw USB/HID barcode scanner input by removing CR/LF and control characters. */
export function normalizeBarcodeInput(raw: string): string {
  return raw.replace(/[\r\n\t\u0000-\u001F\u007F]+/g, "").trim();
}

/**
 * Parse a QR payload (`PORTAL-TAMU:VST-...`), a tracking URL (`/lacak/VST-...?token=...`),
 * or a plain visit code (`VST-...`) into normalized uppercase code and optional tracking token.
 */
export function parseQrVisitInput(raw: string): ParsedQrPayload {
  const cleaned = normalizeBarcodeInput(raw);
  if (!cleaned) {
    return { visitCode: "", trackingToken: null };
  }

  const pref = cleaned.match(PREFIX_RE);
  if (pref && pref[1]) {
    return { visitCode: pref[1].toUpperCase(), trackingToken: null };
  }

  try {
    if (cleaned.startsWith("http://") || cleaned.startsWith("https://") || cleaned.startsWith("/")) {
      const parsed = new URL(
        cleaned.startsWith("/") ? `https://portal.local${cleaned}` : cleaned,
      );
      const token = parsed.searchParams.get("token");
      const codeMatch = parsed.pathname.match(VISIT_CODE_RE);
      if (codeMatch && codeMatch[1]) {
        return {
          visitCode: codeMatch[1].toUpperCase(),
          trackingToken: token && token.trim() ? token.trim() : null,
        };
      }
    }
  } catch {
    // Fall through to regex extraction for partial strings.
  }

  const codeMatch = cleaned.match(VISIT_CODE_RE);
  if (codeMatch && codeMatch[1]) {
    return { visitCode: codeMatch[1].toUpperCase(), trackingToken: null };
  }

  return { visitCode: cleaned.toUpperCase(), trackingToken: null };
}

export interface PickedUploadResult {
  file: File;
  name: string;
  size: number;
  type: string;
}

const MAX_LETTER_BYTES = 5 * 1024 * 1024;
const MAX_IMAGE_BYTES = 2 * 1024 * 1024;

export async function pickVisitLetterFile(): Promise<PickedUploadResult | null> {
  const picked = await Picker.pickFiles({
    multiple: false,
    maxSize: MAX_LETTER_BYTES,
    filters: [
      {
        name: "Surat Resmi (PDF / Gambar)",
        extensions: ["pdf", "jpg", "jpeg", "png", "webp"],
      },
    ],
  });
  const first = picked[0];
  if (!first) return null;
  if (first.status === "tooLarge" || !first.file) {
    throw new Error("Ukuran berkas surat maksimal 5 MB.");
  }
  return {
    file: first.file,
    name: first.name,
    size: first.size,
    type: first.type,
  };
}

export async function pickVisitorPhotoFile(): Promise<PickedUploadResult | null> {
  const picked = await Picker.pickImages({
    multiple: false,
    maxDimension: 1280,
    quality: 0.85,
    format: "compatible",
  });
  const first = picked[0];
  if (!first) return null;
  if (first.file.size > MAX_IMAGE_BYTES) {
    throw new Error("Ukuran foto maksimal 2 MB.");
  }
  return {
    file: first.file,
    name: first.file.name || "foto-tamu.jpg",
    size: first.file.size,
    type: first.file.type || "image/jpeg",
  };
}

export async function pickAgencyLogoFile(): Promise<PickedUploadResult | null> {
  const picked = await Picker.pickImages({
    multiple: false,
    maxDimension: 512,
    quality: 0.9,
    format: "compatible",
  });
  const first = picked[0];
  if (!first) return null;
  if (first.file.size > MAX_IMAGE_BYTES) {
    throw new Error("Ukuran logo OPD maksimal 2 MB.");
  }
  return {
    file: first.file,
    name: first.file.name || "logo-opd.png",
    size: first.file.size,
    type: first.file.type || "image/png",
  };
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
