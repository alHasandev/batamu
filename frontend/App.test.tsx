import { expect, open, test } from "nsh/test";

const BASE = "http://localhost:8000/api/v1";

const AGENCY_DISKOMINFO = {
  id: "11111111-1111-4111-8111-111111111111",
  slug: "diskominfo",
  name: "Dinas Komunikasi dan Informatika",
  short_name: "DISKOMINFO",
  logo_object_key: null,
  operating_hours_json: {
    timezone: "Asia/Jakarta",
    days: {
      mon: { open: "08:00", close: "16:00" },
      tue: { open: "08:00", close: "16:00" },
    },
  },
  require_letter_for_group: true,
  use_visitor_badge: true,
};

const AGENCY_BAPPEDA = {
  id: "22222222-2222-4222-8222-222222222222",
  slug: "bappeda",
  name: "Badan Perencanaan Pembangunan Daerah",
  short_name: "BAPPEDA",
  logo_object_key: "agencies/222/branding/logo.png",
  operating_hours_json: {
    timezone: "Asia/Jakarta",
    days: { mon: { open: "08:00", close: "16:00" } },
  },
  require_letter_for_group: false,
  use_visitor_badge: false,
};

const DEPT_SPBE = {
  id: "dddddddd-1111-4111-8111-111111111111",
  agency_id: AGENCY_DISKOMINFO.id,
  parent_id: null,
  name: "Bidang Aplikasi Informatika",
  code: "APTIKA",
  is_active: true,
  created_at: "2026-12-01T01:00:00Z",
  updated_at: "2026-12-01T01:00:00Z",
};

const LOC_LOBI = {
  id: "aaaaaaaa-1111-4111-8111-111111111111",
  agency_id: AGENCY_DISKOMINFO.id,
  name: "Lobi Gedung Utama",
  address: "Jl. Balai Kota No. 1",
  has_kiosk_pin: true,
  is_active: true,
  created_at: "2026-12-01T01:00:00Z",
  updated_at: "2026-12-01T01:00:00Z",
};

const HOST_BUDI = {
  id: "hhhhhhhh-1111-4111-8111-111111111111",
  agency_id: AGENCY_DISKOMINFO.id,
  department_id: DEPT_SPBE.id,
  role: "approver_host" as const,
  full_name: "Budi Santoso, S.Kom",
  job_title: "Kabid Aptika",
};

function makeVisit(overrides: Record<string, unknown> = {}) {
  return {
    id: "vvvvvvvv-1111-4111-8111-111111111111",
    agency_id: AGENCY_DISKOMINFO.id,
    department_id: DEPT_SPBE.id,
    location_id: LOC_LOBI.id,
    meeting_room_id: null,
    host_user_id: HOST_BUDI.id,
    visit_code: "BJM-2026120101",
    visit_kind: "scheduled",
    party_type: "group",
    status: "rescheduled",
    is_vip: false,
    vip_tier: null,
    protocol_officer_user_id: null,
    protocol_notes: null,
    parking_slot: null,
    vip_priority_notified_at: null,
    visitor_name: "Rina Kartika",
    visitor_origin: "Pemkab Sumedang",
    visitor_phone_masked: "0812*****789",
    visitor_email: "rina@sumedang.go.id",
    id_doc_type: "ktp",
    id_doc_number_masked: "3211********0004",
    has_photo: true,
    has_letter: true,
    planned_guest_count: 3,
    actual_guest_count: null,
    purpose_category: "Koordinasi",
    purpose_detail: "Studi tiru layanan SPBE",
    scheduled_start_at: "2026-12-14T02:00:00Z",
    scheduled_end_at: "2026-12-14T03:30:00Z",
    visitor_badge_number: null,
    checked_in_at: null,
    checked_out_at: null,
    anonymized_at: null,
    created_at: "2026-12-10T04:00:00Z",
    ...overrides,
  };
}

function headerValue(headers: Record<string, string>, name: string): string | undefined {
  const lower = name.toLowerCase();
  for (const [k, v] of Object.entries(headers)) {
    if (k.toLowerCase() === lower) return v;
  }
  return undefined;
}

test("portal publik: direktori OPD, pengajuan rombongan dengan surat & UU PDP, dan pelacakan QR", async () => {
  let currentStatus = "rescheduled";

  const app = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-pub-123" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Unauthenticated" } },
      [`GET ${BASE}/public/agencies`]: {
        body: { data: [AGENCY_DISKOMINFO, AGENCY_BAPPEDA] },
      },
      [`GET ${BASE}/public/agencies?q=*`]: (req) => ({
        body: {
          data: req.url.toLowerCase().includes("bappeda")
            ? [AGENCY_BAPPEDA]
            : [AGENCY_DISKOMINFO],
        },
      }),
      [`GET ${BASE}/public/agencies/diskominfo`]: {
        body: {
          agency: AGENCY_DISKOMINFO,
          departments: [{ id: DEPT_SPBE.id, parent_id: null, name: DEPT_SPBE.name, code: DEPT_SPBE.code }],
          locations: [{ id: LOC_LOBI.id, name: LOC_LOBI.name, address: LOC_LOBI.address }],
          meeting_rooms: [],
          hosts: [{ id: HOST_BUDI.id, department_id: DEPT_SPBE.id, full_name: HOST_BUDI.full_name, job_title: HOST_BUDI.job_title }],
        },
      },
      [`POST ${BASE}/public/agencies/diskominfo/visits`]: (req) => {
        expect(headerValue(req.headers, "x-csrf-token")).toBe("csrf-pub-123");
        return {
          status: 201,
          body: {
            visit: makeVisit({ status: "submitted" }),
            visit_code: "BJM-2026120101",
            tracking_token: "tok-rahasia-001",
            tracking_url: "/lacak/BJM-2026120101?token=tok-rahasia-001",
            members: [
              { id: "m1", full_name: "Andi Staf", title_or_role: "Analis", checked_in: false },
            ],
            warnings: [
              {
                code: "outside_operating_hours",
                message: "Jadwal usulan berada di luar jam layanan reguler; permohonan tetap tercatat.",
              },
            ],
          },
        };
      },
      [`GET ${BASE}/public/visits/BJM-2026120101*`]: () => ({
        body: {
          data: makeVisit({ status: currentStatus }),
          agency: AGENCY_DISKOMINFO,
          department: { id: DEPT_SPBE.id, parent_id: null, name: DEPT_SPBE.name, code: DEPT_SPBE.code },
          location: { id: LOC_LOBI.id, name: LOC_LOBI.name, address: LOC_LOBI.address },
          meeting_room: null,
          host: { id: HOST_BUDI.id, department_id: DEPT_SPBE.id, full_name: HOST_BUDI.full_name, job_title: HOST_BUDI.job_title },
          members: [{ id: "m1", full_name: "Andi Staf", title_or_role: "Analis", checked_in: false }],
          events: [{ id: "e1", event_type: "visit.submitted", note: null, metadata_json: {}, created_at: "2026-12-10T04:00:00Z" }],
          can_confirm_reschedule: currentStatus === "rescheduled",
          can_cancel: currentStatus === "rescheduled" || currentStatus === "approved",
          has_qr_pass: currentStatus === "approved",
          survey_eligible: false,
          survey: null,
        },
      }),
      [`POST ${BASE}/public/visits/BJM-2026120101/confirm-reschedule`]: () => {
        currentStatus = "approved";
        return {
          body: {
            data: makeVisit({ status: "approved" }),
            agency: AGENCY_DISKOMINFO,
            department: { id: DEPT_SPBE.id, parent_id: null, name: DEPT_SPBE.name, code: DEPT_SPBE.code },
            location: { id: LOC_LOBI.id, name: LOC_LOBI.name, address: LOC_LOBI.address },
            meeting_room: null,
            host: { id: HOST_BUDI.id, department_id: DEPT_SPBE.id, full_name: HOST_BUDI.full_name, job_title: HOST_BUDI.job_title },
            members: [{ id: "m1", full_name: "Andi Staf", title_or_role: "Analis", checked_in: false }],
            events: [],
            can_confirm_reschedule: false,
            can_cancel: true,
            has_qr_pass: true,
            survey_eligible: false,
            survey: null,
          },
        };
      },
      [`POST ${BASE}/public/visits/BJM-2026120101/cancel`]: () => {
        currentStatus = "cancelled";
        return {
          body: {
            data: makeVisit({ status: "cancelled" }),
            agency: AGENCY_DISKOMINFO,
            department: null,
            location: null,
            meeting_room: null,
            host: null,
            members: [],
            events: [],
            can_confirm_reschedule: false,
            can_cancel: false,
            has_qr_pass: false,
          },
        };
      },
    },
  });

  await app.waitFor("text:Dinas Komunikasi dan Informatika");
  expect(app.texts()).toContain("Cari instansi atau OPD");
  expect(app.texts()).toContain("2 instansi ditemukan");
  expect(app.texts()).toContain("Badan Perencanaan Pembangunan Daerah");

  // Search OPD
  await app.type("id:home-agency-search", "BAPPEDA");
  await app.press("id:home-agency-search-btn");
  await app.waitFor("text:Badan Perencanaan Pembangunan Daerah");

  // Go back to DISKOMINFO by resetting search & pressing select
  await app.press("Atur Ulang");
  await app.waitFor("id:select-agency-diskominfo");
  await app.press("id:select-agency-diskominfo");
  await app.waitFor("text:Formulir Pengajuan Kunjungan");

  // Switch to Rombongan + fill visitor fields + attach PDF letter + UU PDP consent
  await app.press("id:party-group-btn");
  await app.type("id:visit-visitor-name", "Rina Kartika");
  await app.type("id:visit-visitor-origin", "Pemkab Sumedang");
  await app.type("id:visit-visitor-phone", "08123456789");
  await app.type("id:visit-visitor-email", "rina@sumedang.go.id");
  await app.type("id:visit-doc-number", "3211010101900004");

  app.onPick(() => [
    {
      name: "surat-tugas.pdf",
      type: "application/pdf",
      data: new Uint8Array([37, 80, 68, 70]),
    },
  ]);
  await app.press("id:visit-pick-letter-btn");
  await app.waitFor("text:Terpilih: surat-tugas.pdf (4 B)");

  await app.press("id:visit-consent-checkbox");
  await app.press("id:visit-submit-btn");

  await app.waitFor("text:Permohonan Kunjungan Berhasil Dikirim");
  expect(app.texts()).toContain("BJM-2026120101");
  expect(app.texts()).toContain("Peringatan Jadwal (Non-Blocking)");

  // Copy tracking link & navigate to tracking ticket page
  await app.press("Salin Tautan Pelacakan");
  expect(app.clipboard()).toBe("/lacak/BJM-2026120101?token=tok-rahasia-001");

  await app.press("id:visit-open-tracking-btn");
  await app.waitFor("id:track-confirm-reschedule-btn");

  // Confirm proposed reschedule -> activates QR ticket + printable pass
  await app.press("id:track-confirm-reschedule-btn");
  await app.waitFor("id:track-open-pass-btn");

  await app.press("id:track-open-pass-btn");
  await app.press("id:track-download-png-btn");
  expect(app.openedUrls()).toEqual([
    `${BASE}/public/visits/BJM-2026120101/pass?token=tok-rahasia-001`,
    `${BASE}/public/visits/BJM-2026120101/qr?token=tok-rahasia-001&format=png`,
  ]);

  // Cancel visit via modal
  await app.press("id:track-cancel-open-btn");
  await app.waitFor("id:track-cancel-confirm-btn");
  await app.type("id:track-cancel-reason", "Jadwal ditunda instansi.");
  await app.press("id:track-cancel-confirm-btn");
  await app.waitFor("text:Kunjungan berhasil dibatalkan.");
});

test("mode kiosk: unlock PIN Lokasi, scan QR check-in dengan auto-reset countdown, dan lock kembali", async () => {
  const app = await open("./App.tsx", {
    platform: "web",
    width: 1024,
    height: 768,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-kiosk-1" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/kiosk/session`]: { status: 401, body: { message: "Locked" } },
      [`GET ${BASE}/public/agencies`]: { body: { data: [AGENCY_DISKOMINFO] } },
      [`GET ${BASE}/public/agencies/diskominfo`]: {
        body: {
          agency: AGENCY_DISKOMINFO,
          departments: [{ id: DEPT_SPBE.id, parent_id: null, name: DEPT_SPBE.name, code: DEPT_SPBE.code }],
          locations: [{ id: LOC_LOBI.id, name: LOC_LOBI.name, address: LOC_LOBI.address }],
          meeting_rooms: [],
          hosts: [{ id: HOST_BUDI.id, department_id: DEPT_SPBE.id, full_name: HOST_BUDI.full_name, job_title: HOST_BUDI.job_title }],
        },
      },
      [`POST ${BASE}/kiosk/unlock`]: (req) => {
        expect(req.body).toContain("654321");
        return {
          body: {
            agency: AGENCY_DISKOMINFO,
            location: { id: LOC_LOBI.id, name: LOC_LOBI.name, address: LOC_LOBI.address },
            departments: [{ id: DEPT_SPBE.id, parent_id: null, name: DEPT_SPBE.name, code: DEPT_SPBE.code }],
            hosts: [{ id: HOST_BUDI.id, department_id: DEPT_SPBE.id, full_name: HOST_BUDI.full_name, job_title: HOST_BUDI.job_title }],
          },
        };
      },
      [`POST ${BASE}/kiosk/scan`]: (req) => {
        expect(req.body).toContain("BJM-2026120101");
        return {
          body: {
            action: "checked_in",
            visit: makeVisit({ status: "checked_in", checked_in_at: "2026-12-14T02:05:00Z" }),
            members: [],
          },
        };
      },
      [`POST ${BASE}/kiosk/lock`]: { body: { message: "Kiosk dikunci." } },
    },
  });

  await app.press("id:nav-kiosk");
  await app.waitFor("id:kiosk-unlock-btn");

  await app.type("id:kiosk-pin-input", "654321");
  await app.press("id:kiosk-unlock-btn");
  await app.waitFor("id:kiosk-open-scan-btn");

  // Open QR scan touch flow & submit
  await app.press("id:kiosk-open-scan-btn");
  await app.waitFor("id:kiosk-scan-code-input");
  await app.type("id:kiosk-scan-code-input", "PORTAL-TAMU:BJM-2026120101");
  await app.press("id:kiosk-scan-submit");

  await app.waitFor("text:Pendaftaran / Pemindaian Berhasil");
  expect(app.texts()).toContain("Check-in Berhasil — Silakan Masuk");
  await app.press("id:kiosk-back-menu-now");
  await app.waitFor("id:kiosk-open-walkin-btn");

  // Lock Kiosk
  await app.press("id:kiosk-lock-btn");
  await app.waitFor("id:kiosk-unlock-btn");
});

test("resepsionis: login, pemindai QR HID, modal check-in dengan Kartu Tamu, check-out 1 klik, dan walk-in", async () => {
  let currentVisit = makeVisit({ status: "approved" });

  const app = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-recep-1" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/public/agencies`]: { body: { data: [AGENCY_DISKOMINFO] } },
      [`POST ${BASE}/auth/login`]: {
        body: {
          user: {
            id: "uuuuuuuu-2222-4222-8222-222222222222",
            agency_id: AGENCY_DISKOMINFO.id,
            department_id: null,
            role: "receptionist",
            nip: "199101012020012002",
            email: "resepsionis@diskominfo.go.id",
            full_name: "Siti Petugas Lobi",
            job_title: "Resepsionis",
            is_active: true,
            agency: {
              id: AGENCY_DISKOMINFO.id,
              slug: "diskominfo",
              name: AGENCY_DISKOMINFO.name,
              short_name: AGENCY_DISKOMINFO.short_name,
            },
          },
        },
      },
      [`GET ${BASE}/notifications*`]: { body: { data: [], unread_count: 0 } },
      [`GET ${BASE}/agency/departments*`]: { body: { data: [DEPT_SPBE] } },
      [`GET ${BASE}/agency/locations*`]: { body: { data: [LOC_LOBI] } },
      [`GET ${BASE}/agency/meeting-rooms*`]: { body: { data: [] } },
      [`GET ${BASE}/agency/hosts`]: { body: { data: [HOST_BUDI] } },
      [`GET ${BASE}/agency/visits`]: () => ({ body: { data: [currentVisit] } }),
      [`GET ${BASE}/agency/visits?*`]: () => ({ body: { data: [currentVisit] } }),
      [`GET ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111`]: () => ({
        body: {
          data: currentVisit,
          members: [
            { id: "m1", full_name: "Andi Staf", title_or_role: "Analis", checked_in: false, anonymized_at: null },
          ],
          events: [],
        },
      }),
      [`POST ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111/check-in`]: (req) => {
        expect(req.body).toContain("KT-088");
        currentVisit = makeVisit({
          status: "checked_in",
          actual_guest_count: 4,
          visitor_badge_number: "KT-088",
        });
        return {
          body: { data: currentVisit, members: [], events: [] },
        };
      },
      [`POST ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111/check-out`]: () => {
        currentVisit = makeVisit({ status: "checked_out" });
        return { body: { data: currentVisit, members: [], events: [] } };
      },
      [`POST ${BASE}/agency/visits/walk-in`]: (req) => {
        expect(req.body).toContain("Tamu Walkin Lobi");
        return {
          status: 201,
          body: {
            data: makeVisit({
              visit_code: "BJM-2026120102",
              visitor_name: "Tamu Walkin Lobi",
              visit_kind: "walk_in",
              status: "checked_in",
              visitor_badge_number: "KT-099",
            }),
            members: [],
            events: [],
          },
        };
      },
    },
  });

  await app.press("id:header-login-btn");
  await app.waitFor("id:login-submit-btn");
  await app.type("id:login-email-input", "resepsionis@diskominfo.go.id");
  await app.type("id:login-password-input", "PasswordKuat123!");
  await app.press("id:login-submit-btn");

  await app.waitFor("id:recep-scanner-input");

  await app.press("id:header-profile-btn");
  await app.waitFor("id:header-logout-btn");
  await app.press("id:header-change-pwd-btn");
  await app.waitFor("text:Kata Sandi Saat Ini");
  await app.press("Batal");

  // Simulate USB HID scan & submit
  await app.type("id:recep-scanner-input", "PORTAL-TAMU:BJM-2026120101");
  await app.press("id:recep-scanner-submit");

  await app.waitFor("id:recep-confirm-checkin-btn");
  await app.clear("id:recep-actual-count");
  await app.type("id:recep-actual-count", "4");
  await app.type("id:recep-badge-number", "KT-088");
  await app.press("id:recep-confirm-checkin-btn");

  await app.waitFor("id:recep-checkout-BJM-2026120101");
  await app.waitFor("id:recep-print-latest");
  await app.waitFor("id:recep-print-BJM-2026120101");
  await app.press("id:recep-checkout-BJM-2026120101");
  await app.waitFor("text:Check-out BJM-2026120101 (Rina Kartika) selesai.");

  // Quick Walk-in modal
  await app.press("id:recep-open-walkin-btn");
  await app.waitFor("id:recep-walkin-submit");
  await app.type("id:recep-walkin-name", "Tamu Walkin Lobi");
  await app.type("id:recep-walkin-badge", "KT-099");
  await app.press("id:recep-walkin-submit");
  await app.waitFor("text:Tamu Langsung BJM-2026120102 (Tamu Walkin Lobi) tercatat check-in.");
  await app.waitFor("id:recep-print-latest");
});

test("panel TU / Tuan Rumah: notifikasi in-app, pratinjau surat, reschedule, dan tolak beralasan wajib", async () => {
  let queueVisit = makeVisit({ status: "submitted" });

  const app = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-tu-1" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/public/agencies`]: { body: { data: [AGENCY_DISKOMINFO] } },
      [`POST ${BASE}/auth/login`]: {
        body: {
          user: {
            id: HOST_BUDI.id,
            agency_id: AGENCY_DISKOMINFO.id,
            department_id: DEPT_SPBE.id,
            role: "approver_host",
            nip: "198801012015011001",
            email: "budi.host@diskominfo.go.id",
            full_name: HOST_BUDI.full_name,
            job_title: HOST_BUDI.job_title,
            is_active: true,
            agency: {
              id: AGENCY_DISKOMINFO.id,
              slug: "diskominfo",
              name: AGENCY_DISKOMINFO.name,
              short_name: AGENCY_DISKOMINFO.short_name,
            },
          },
        },
      },
      [`GET ${BASE}/notifications*`]: {
        body: {
          unread_count: 1,
          data: [
            {
              id: "notif-1",
              agency_id: AGENCY_DISKOMINFO.id,
              user_id: HOST_BUDI.id,
              channel: "in_app",
              template: "visit.submitted",
              payload_json: { visit_code: "BJM-2026120101", visitor_name: "Rina Kartika" },
              status: "sent",
              read_at: null,
              sent_at: "2026-12-10T04:00:00Z",
              created_at: "2026-12-10T04:00:00Z",
            },
          ],
        },
      },
      [`POST ${BASE}/notifications/notif-1/read`]: {
        body: {
          unread_count: 0,
          data: {
            id: "notif-1",
            agency_id: AGENCY_DISKOMINFO.id,
            user_id: HOST_BUDI.id,
            channel: "in_app",
            template: "visit.submitted",
            payload_json: { visit_code: "BJM-2026120101", visitor_name: "Rina Kartika" },
            status: "sent",
            read_at: "2026-12-10T05:00:00Z",
            sent_at: "2026-12-10T04:00:00Z",
            created_at: "2026-12-10T04:00:00Z",
          },
        },
      },
      [`GET ${BASE}/agency/departments*`]: { body: { data: [DEPT_SPBE] } },
      [`GET ${BASE}/agency/locations*`]: { body: { data: [LOC_LOBI] } },
      [`GET ${BASE}/agency/meeting-rooms*`]: { body: { data: [] } },
      [`GET ${BASE}/agency/hosts`]: { body: { data: [HOST_BUDI] } },
      [`GET ${BASE}/agency/settings`]: {
        body: {
          data: {
            ...AGENCY_DISKOMINFO,
            letterhead_json: {},
            pii_retention_days: 365,
            is_active: true,
            updated_at: "2026-12-01T00:00:00Z",
          },
        },
      },
      [`GET ${BASE}/agency/visits`]: () => ({ body: { data: [queueVisit] } }),
      [`GET ${BASE}/agency/visits?*`]: () => ({ body: { data: [queueVisit] } }),
      [`GET ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111`]: () => ({
        body: { data: queueVisit, members: [], events: [] },
      }),
      [`POST ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111/reschedule`]: () => {
        queueVisit = makeVisit({ status: "rescheduled" });
        return {
          body: {
            data: queueVisit,
            members: [],
            events: [],
            warnings: [
              { code: "host_overlap", message: "Tuan Rumah memiliki jadwal lain pada jam tersebut." },
            ],
          },
        };
      },
      [`POST ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111/reject`]: (req) => {
        expect(req.body).toContain("Pimpinan unit kerja sedang dinas luar");
        queueVisit = makeVisit({ status: "rejected" });
        return { body: { data: queueVisit, members: [], events: [] } };
      },
    },
  });

  await app.press("id:header-login-btn");
  await app.waitFor("id:login-submit-btn");
  await app.type("id:login-email-input", "budi.host@diskominfo.go.id");
  await app.type("id:login-password-input", "PasswordKuat123!");
  await app.press("id:login-submit-btn");

  await app.waitFor("id:approver-preview-letter-btn");

  // Preview letter triggers external signed/protected download
  await app.press("id:approver-preview-letter-btn");
  expect(app.openedUrls()).toContain(
    `${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111/attachments/letter`,
  );

  // Check Notifications bell & mark read
  await app.press("id:header-notifications-btn");
  await app.waitFor("text:Permohonan Baru BJM-2026120101");
  await app.press("Tandai Dibaca");
  await app.waitFor("text:Dibaca");
  await app.press("Tutup");

  // Propose reschedule -> shows non-blocking warning
  await app.press("id:approver-action-reschedule");
  await app.waitFor("id:approver-confirm-resched-btn");
  await app.press("id:approver-confirm-resched-btn");
  await app.waitFor("text:Tuan Rumah memiliki jadwal lain pada jam tersebut.");

  // Reject with mandatory reason
  await app.press("id:approver-action-reject");
  await app.waitFor("id:approver-confirm-reject-btn");
  await app.type("id:approver-reject-reason-input", "Pimpinan unit kerja sedang dinas luar");
  await app.press("id:approver-confirm-reject-btn");
  await app.waitFor("text:Permohonan BJM-2026120101 telah ditolak.");
});

test("panel admin OPD & portal induk: laporan + ekspor, unmask PII, master data, dan tata kelola portal induk", async () => {
  const adminDepts = [DEPT_SPBE];
  const adminLocs = [LOC_LOBI];
  const parentAgencies = [
    {
      ...AGENCY_DISKOMINFO,
      pii_retention_days: 365,
      is_active: true,
      department_count: 1,
      location_count: 1,
      admin_count: 1,
      created_at: "2026-12-01T00:00:00Z",
      updated_at: "2026-12-01T00:00:00Z",
    },
  ];

  // Part A: Agency Admin workflow
  const app = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-admin-1" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/public/agencies`]: { body: { data: [AGENCY_DISKOMINFO] } },
      [`POST ${BASE}/auth/login`]: {
        body: {
          user: {
            id: "admin-1",
            agency_id: AGENCY_DISKOMINFO.id,
            department_id: null,
            role: "agency_admin",
            nip: "198601012010011005",
            email: "admin@diskominfo.go.id",
            full_name: "Admin Diskominfo",
            job_title: "Admin OPD",
            is_active: true,
            agency: {
              id: AGENCY_DISKOMINFO.id,
              slug: "diskominfo",
              name: AGENCY_DISKOMINFO.name,
              short_name: AGENCY_DISKOMINFO.short_name,
            },
          },
        },
      },
      [`GET ${BASE}/notifications*`]: { body: { data: [], unread_count: 0 } },
      [`GET ${BASE}/agency/departments*`]: () => ({ body: { data: adminDepts } }),
      [`POST ${BASE}/agency/departments`]: {
        status: 201,
        body: {
          data: {
            ...DEPT_SPBE,
            id: "dept-new",
            name: "Bidang Statistik",
            code: "STAT",
          },
        },
      },
      [`GET ${BASE}/agency/locations*`]: () => ({ body: { data: adminLocs } }),
      [`GET ${BASE}/agency/meeting-rooms/availability*`]: { body: { date: "2026-12-11", timezone: "Asia/Jakarta", data: [] } },
      [`GET ${BASE}/agency/meeting-rooms*`]: { body: { data: [] } },
      [`GET ${BASE}/agency/users`]: { body: { data: [] } },
      [`GET ${BASE}/agency/settings`]: {
        body: {
          data: {
            ...AGENCY_DISKOMINFO,
            letterhead_json: { header_line_1: "PEMKOT", header_line_2: "DISKOMINFO", address: "Jl. Merdeka" },
            pii_retention_days: 365,
            is_active: true,
            updated_at: "2026-12-01T00:00:00Z",
          },
        },
      },
      [`POST ${BASE}/agency/settings/logo`]: {
        body: {
          data: {
            ...AGENCY_DISKOMINFO,
            logo_object_key: "agencies/111/branding/logo.png",
            letterhead_json: { header_line_1: "PEMKOT", header_line_2: "DISKOMINFO", address: "Jl. Merdeka" },
            pii_retention_days: 365,
            is_active: true,
            updated_at: "2026-12-01T00:00:00Z",
          },
        },
      },
      [`GET ${BASE}/agency/visits*`]: { body: { data: [makeVisit()] } },
      [`GET ${BASE}/agency/reports/logbook*`]: {
        body: {
          page: 1, size: 10, has_next: false, timezone: "Asia/Makassar",
          data: [{
            date: "2026-12-01", arrival: "2026-12-01 08:15", departure: "2026-12-01 09:30",
            visit: { ...makeVisit(), id: "demo", department_name: "Aptika", has_letter: true,
              checked_in_at: "2026-12-01T00:15:00Z", checked_out_at: "2026-12-01T01:30:00Z" },
          }],
        },
      },
      [`POST ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111/unmask-pii`]: (req) => {
        expect(req.body).toContain("Verifikasi petugas pos");
        return {
          body: {
            visit_id: "vvvvvvvv-1111-4111-8111-111111111111",
            visit_code: "BJM-2026120101",
            visitor_phone: "08123456789",
            id_doc_type: "ktp",
            id_doc_number: "3211010101900004",
            audit_log_id: "audit-999",
          },
        };
      },
      [`GET ${BASE}/agency/reports/summary*`]: {
        body: {
          agency: { id: AGENCY_DISKOMINFO.id, slug: "diskominfo", name: AGENCY_DISKOMINFO.name, short_name: "DISKOMINFO" },
          period: { from: null, to: null, timezone: "Asia/Jakarta" },
          totals: {
            total_visits: 24,
            total_planned_guests: 40,
            total_actual_guests: 38,
            scheduled_count: 18,
            walk_in_count: 6,
            individual_count: 19,
            group_count: 5,
            approved_or_attended_count: 20,
            rejected_count: 2,
            approval_rate_percent: 90.9,
            auto_closed_unreported_count: 1,
            anonymized_count: 3,
          },
          ikm_summary: { respondent_count: 10, ikm_value: 91.25, service_grade: "A", service_label: "Sangat Baik" },
          by_status: { submitted: 1, approved: 5, rejected: 2, rescheduled: 0, checked_in: 3, checked_out: 12, auto_closed_unreported: 1, cancelled: 0, expired: 0 },
          by_department: [{ department_id: DEPT_SPBE.id, department_name: DEPT_SPBE.name, department_code: "APTIKA", total_visits: 24, scheduled_count: 18, walk_in_count: 6, total_actual_guests: 38, auto_closed_unreported_count: 1 }],
          by_location: [{ location_id: LOC_LOBI.id, location_name: LOC_LOBI.name, total_visits: 24 }],
          by_purpose_category: [{ purpose_category: "Koordinasi", total_visits: 15 }],
          daily_series: [],
        },
      },
      [`GET ${BASE}/agency/reports/ikm*`]: {
        body: {
          agency: { id: AGENCY_DISKOMINFO.id, slug: "diskominfo", name: AGENCY_DISKOMINFO.name, short_name: "DISKOMINFO" },
          period: { from: null, to: null, timezone: "Asia/Jakarta" },
          respondent_count: 10,
          eligible_visit_count: 13,
          response_rate_percent: 76.92,
          nrr_weighted: 3.65,
          ikm_value: 91.25,
          service_grade: "A",
          service_label: "Sangat Baik",
          elements: [
            { code: "U1", label: "Persyaratan", average_score: 3.8, weighted_score: 0.4222 },
          ],
          by_department: [
            { department_id: DEPT_SPBE.id, department_name: DEPT_SPBE.name, department_code: "APTIKA", respondent_count: 10, ikm_value: 91.25, service_grade: "A", service_label: "Sangat Baik" },
          ],
          recent_feedbacks: [
            { department_name: DEPT_SPBE.name, ikm_value: 91.25, service_grade: "A", feedback_comment: "Pelayanan sangat tertib.", submitted_channel: "web_tracking", submitted_at: "2026-12-10T05:00:00Z" },
          ],
        },
      },
    },
  });

  await app.press("id:header-login-btn");
  await app.waitFor("id:login-submit-btn");
  await app.type("id:login-email-input", "admin@diskominfo.go.id");
  await app.type("id:login-password-input", "PasswordKuat123!");
  await app.press("id:login-submit-btn");

  await app.waitFor("text:Panel Admin OPD & Laporan");
  await app.waitFor("text:90.9%");

  // Export CSV/XLSX/PDF
  await app.press("id:admin-export-csv");
  await app.press("id:admin-export-pdf");
  expect(app.openedUrls()).toEqual([
    `${BASE}/agency/reports/export?format=csv`,
    `${BASE}/agency/reports/export?format=pdf`,
  ]);

  await app.press("id:admin-tab-logbook");
  await app.waitFor("text:1 j 15 m");
  await app.press("id:book-detail-demo");
  await app.waitFor("text:Lihat surat tugas");
  await app.press("id:book-close");
  await app.type("id:book-period", "2026-12");
  await app.type("id:book-search", "BJM");
  await app.press("id:book-apply");
  await app.waitFor("id:book-csv");
  await app.press("id:book-csv");
  expect(app.openedUrls()[2]).toEqual(
    `${BASE}/agency/reports/export?format=csv&search=BJM&from=2026-12-01&to=2026-12-31`,
  );

  // Unmask PII with reason
  await app.press("id:admin-tab-visits");
  await app.waitFor("id:admin-unmask-BJM-2026120101");
  await app.press("id:admin-unmask-BJM-2026120101");
  await app.waitFor("id:admin-confirm-unmask-btn");
  await app.type("id:admin-unmask-reason-input", "Verifikasi petugas pos");
  await app.press("id:admin-confirm-unmask-btn");
  await app.waitFor("text:Nomor Telepon: 08123456789");
  await app.press("Tutup");

  // Upload OPD logo in Settings tab
  app.onPick(() => [
    {
      name: "logo.png",
      type: "image/png",
      data: new Uint8Array([137, 80, 78, 71]),
    },
  ]);
  await app.press("id:admin-tab-settings");
  await app.waitFor("id:admin-upload-logo-btn");
  await app.press("id:admin-upload-logo-btn");
  await app.waitFor("text:Logo OPD berhasil diperbarui dan akan tampil di portal & ekspor PDF.");

  // Part B: Super Admin Parent Portal in clean session
  const parentApp = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-super-1" } },
      [`GET ${BASE}/auth/me`]: {
        body: {
          user: {
            id: "super-1",
            agency_id: null,
            department_id: null,
            role: "super_admin",
            nip: null,
            email: "super@portal.go.id",
            full_name: "Super Admin Portal Induk",
            job_title: "Administrator Utama",
            is_active: true,
            agency: null,
          },
        },
      },
      [`GET ${BASE}/parent/reports/overview*`]: {
        body: {
          period: { from: null, to: null, timezone: "Asia/Jakarta" },
          totals: {
            total_agencies: 5,
            active_agencies: 5,
            total_visits: 120,
            scheduled_count: 90,
            walk_in_count: 30,
            scheduled_ratio_percent: 75,
            walk_in_ratio_percent: 25,
            individual_count: 100,
            group_count: 20,
            total_actual_guests: 165,
            auto_closed_unreported_count: 4,
            approval_rate_percent: 88.5,
            anonymized_count: 12,
          },
          ikm_summary: { respondent_count: 15, ikm_value: 89.4, service_grade: "A", service_label: "Sangat Baik" },
          by_status: { submitted: 5, approved: 20, rejected: 8, rescheduled: 2, checked_in: 10, checked_out: 71, auto_closed_unreported: 4, cancelled: 0, expired: 0 },
          by_agency: [
            {
              agency_id: AGENCY_DISKOMINFO.id,
              slug: "diskominfo",
              name: AGENCY_DISKOMINFO.name,
              short_name: "DISKOMINFO",
              is_active: true,
              total_visits: 50,
              scheduled_count: 40,
              walk_in_count: 10,
              auto_closed_unreported_count: 1,
              approved_or_attended_count: 42,
              rejected_count: 3,
              approval_rate_percent: 93.3,
              total_actual_guests: 70,
            },
          ],
          daily_series: [],
        },
      },
      [`GET ${BASE}/parent/reports/ikm*`]: {
        body: {
          period: { from: null, to: null, timezone: "Asia/Jakarta" },
          respondent_count: 15,
          eligible_visit_count: 75,
          response_rate_percent: 20,
          nrr_weighted: 3.576,
          ikm_value: 89.4,
          service_grade: "A",
          service_label: "Sangat Baik",
          elements: [{ code: "U1", label: "Persyaratan", average_score: 3.7, weighted_score: 0.411 }],
          by_agency: [
            {
              agency_id: AGENCY_DISKOMINFO.id,
              slug: "diskominfo",
              name: AGENCY_DISKOMINFO.name,
              short_name: "DISKOMINFO",
              respondent_count: 15,
              eligible_visit_count: 50,
              response_rate_percent: 30,
              ikm_value: 89.4,
              service_grade: "A",
              service_label: "Sangat Baik",
            },
          ],
        },
      },
      [`GET ${BASE}/parent/agencies*`]: { body: { data: parentAgencies } },
      [`POST ${BASE}/parent/agencies`]: (req) => {
        expect(req.body).toContain("bapenda");
        return {
          status: 201,
          body: {
            data: {
              ...parentAgencies[0],
              id: "ag-new",
              slug: "bapenda",
              name: "Badan Pendapatan Daerah",
              short_name: "BAPENDA",
              admin_count: 0,
            },
          },
        };
      },
      [`GET ${BASE}/parent/audit-logs*`]: {
        body: {
          data: [
            {
              id: "log-1",
              agency_id: AGENCY_DISKOMINFO.id,
              agency_name: AGENCY_DISKOMINFO.name,
              agency_short_name: "DISKOMINFO",
              actor_user_id: "admin-1",
              actor_name: "Admin Diskominfo",
              action: "visit.pii_unmasked",
              target_type: "visit",
              target_id: "vvvvvvvv-1111-4111-8111-111111111111",
              metadata_json: { reason: "Verifikasi petugas pos" },
              ip_address: "127.0.0.1",
              user_agent: "NSH",
              created_at: "2026-12-10T06:00:00Z",
            },
          ],
        },
      },
    },
  });

  await parentApp.waitFor("id:nav-parent");
  await parentApp.press("id:nav-parent");
  await parentApp.waitFor("text:Portal Induk Eksekutif & Tata Kelola Multi-OPD");
  expect(parentApp.texts()).toContain("120");
  expect(parentApp.texts()).toContain("Persetujuan: 88.5%");

  await parentApp.press("id:parent-tab-agencies");
  await parentApp.waitFor("id:parent-add-agency-btn");
  await parentApp.press("id:parent-add-agency-btn");
  await parentApp.waitFor("id:parent-save-agency-btn");
  await parentApp.type("id:parent-ag-slug", "bapenda");
  await parentApp.type("id:parent-ag-name", "Badan Pendapatan Daerah");
  await parentApp.type("id:parent-ag-short", "BAPENDA");
  await parentApp.press("id:parent-save-agency-btn");
  await parentApp.waitFor("text:OPD baru Badan Pendapatan Daerah berhasil ditambahkan.");

  await parentApp.press("id:parent-tab-audit");
  await parentApp.waitFor("text:visit.pii_unmasked");
});

test("layout responsif mobile dan alur CRUD master data + pelimpahan + buat admin awal OPD", async () => {
  let depts = [DEPT_SPBE];
  let locs = [LOC_LOBI];
  let users: Array<Record<string, unknown>> = [
    {
      ...HOST_BUDI,
      nip: "198801012015011001",
      email: "budi.host@diskominfo.go.id",
      is_active: true,
      created_at: "2026-12-01T00:00:00Z",
      updated_at: "2026-12-01T00:00:00Z",
    },
  ];
  let queueVisit = makeVisit({ status: "submitted" });

  // Part 1: Mobile viewport + TU Approve & Delegate
  const mobileTuApp = await open("./App.tsx", {
    platform: "web",
    width: 390,
    height: 844,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-mob-1" } },
      [`GET ${BASE}/auth/me`]: {
        body: {
          user: {
            id: HOST_BUDI.id,
            agency_id: AGENCY_DISKOMINFO.id,
            department_id: DEPT_SPBE.id,
            role: "approver_host",
            nip: "198801012015011001",
            email: "budi.host@diskominfo.go.id",
            full_name: HOST_BUDI.full_name,
            job_title: HOST_BUDI.job_title,
            is_active: true,
            agency: {
              id: AGENCY_DISKOMINFO.id,
              slug: "diskominfo",
              name: AGENCY_DISKOMINFO.name,
              short_name: AGENCY_DISKOMINFO.short_name,
            },
          },
        },
      },
      [`GET ${BASE}/notifications*`]: { body: { data: [], unread_count: 0 } },
      [`GET ${BASE}/agency/departments*`]: { body: { data: depts } },
      [`GET ${BASE}/agency/locations*`]: { body: { data: locs } },
      [`GET ${BASE}/agency/meeting-rooms*`]: { body: { data: [] } },
      [`GET ${BASE}/agency/hosts`]: { body: { data: [HOST_BUDI] } },
      [`GET ${BASE}/agency/settings`]: {
        body: {
          data: {
            ...AGENCY_DISKOMINFO,
            letterhead_json: {},
            pii_retention_days: 365,
            is_active: true,
            updated_at: "2026-12-01T00:00:00Z",
          },
        },
      },
      [`GET ${BASE}/agency/visits`]: () => ({ body: { data: [queueVisit] } }),
      [`GET ${BASE}/agency/visits?*`]: () => ({ body: { data: [queueVisit] } }),
      [`GET ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111`]: () => ({
        body: { data: queueVisit, members: [], events: [] },
      }),
      [`POST ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111/delegate`]: () => ({
        body: { data: queueVisit, members: [], events: [] },
      }),
      [`POST ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111/approve`]: () => {
        queueVisit = makeVisit({ status: "approved" });
        return { body: { data: queueVisit, members: [], events: [] } };
      },
    },
  });

  await mobileTuApp.waitFor("id:nav-approvals");
  await mobileTuApp.press("id:nav-approvals");
  await mobileTuApp.waitFor("id:approver-action-delegate");

  await mobileTuApp.press("id:approver-action-delegate");
  await mobileTuApp.waitFor("id:approver-confirm-delegate-btn");
  await mobileTuApp.press("id:approver-confirm-delegate-btn");
  await mobileTuApp.waitFor("text:Kunjungan BJM-2026120101 berhasil dialihkan.");

  await mobileTuApp.press("id:approver-action-approve");
  await mobileTuApp.waitFor("id:approver-confirm-approve-btn");
  await mobileTuApp.press("id:approver-confirm-approve-btn");
  await mobileTuApp.waitFor("text:Permohonan BJM-2026120101 disetujui. Tiket QR siap digunakan Tamu.");

  // Part 2: Admin OPD Master Data CRUD + Settings PUT + Parent Initial Admin Creation
  const crudApp = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-crud-1" } },
      [`GET ${BASE}/auth/me`]: {
        body: {
          user: {
            id: "admin-1",
            agency_id: AGENCY_DISKOMINFO.id,
            department_id: null,
            role: "agency_admin",
            nip: "198601012010011005",
            email: "admin@diskominfo.go.id",
            full_name: "Admin Diskominfo",
            job_title: "Admin OPD",
            is_active: true,
            agency: {
              id: AGENCY_DISKOMINFO.id,
              slug: "diskominfo",
              name: AGENCY_DISKOMINFO.name,
              short_name: AGENCY_DISKOMINFO.short_name,
            },
          },
        },
      },
      [`GET ${BASE}/notifications*`]: { body: { data: [], unread_count: 0 } },
      [`GET ${BASE}/agency/reports/summary*`]: {
        body: {
          agency: { id: AGENCY_DISKOMINFO.id, slug: "diskominfo", name: AGENCY_DISKOMINFO.name, short_name: "DISKOMINFO" },
          period: { from: null, to: null, timezone: "Asia/Jakarta" },
          totals: {
            total_visits: 0, total_planned_guests: 0, total_actual_guests: 0,
            scheduled_count: 0, walk_in_count: 0, individual_count: 0, group_count: 0,
            approved_or_attended_count: 0, rejected_count: 0, approval_rate_percent: 0,
            auto_closed_unreported_count: 0, anonymized_count: 0,
          },
          ikm_summary: { respondent_count: 0, ikm_value: 0, service_grade: null, service_label: "Belum Ada Responden" },
          by_status: { submitted: 0, approved: 0, rejected: 0, rescheduled: 0, checked_in: 0, checked_out: 0, auto_closed_unreported: 0, cancelled: 0, expired: 0 },
          by_department: [], by_location: [], by_purpose_category: [], daily_series: [],
        },
      },
      [`GET ${BASE}/agency/reports/ikm*`]: {
        body: {
          agency: { id: AGENCY_DISKOMINFO.id, slug: "diskominfo", name: AGENCY_DISKOMINFO.name, short_name: "DISKOMINFO" },
          period: { from: null, to: null, timezone: "Asia/Jakarta" },
          respondent_count: 0,
          eligible_visit_count: 0,
          response_rate_percent: 0,
          nrr_weighted: 0,
          ikm_value: 0,
          service_grade: null,
          service_label: "Belum Ada Responden",
          elements: [],
          by_department: [],
          recent_feedbacks: [],
        },
      },
      [`GET ${BASE}/agency/visits`]: { body: { data: [] } },
      [`GET ${BASE}/agency/visits?*`]: { body: { data: [] } },
      [`GET ${BASE}/agency/departments*`]: () => ({ body: { data: depts } }),
      [`POST ${BASE}/agency/departments`]: () => {
        const created = { ...DEPT_SPBE, id: "dept-stat", name: "Bidang Statistik", code: "STAT" };
        depts = [...depts, created];
        return { status: 201, body: { data: created } };
      },
      [`GET ${BASE}/agency/locations*`]: () => ({ body: { data: locs } }),
      [`POST ${BASE}/agency/locations`]: (req) => {
        expect(req.body).toContain("778899");
        const created = { ...LOC_LOBI, id: "loc-2", name: "Pos Gerbang Timur", has_kiosk_pin: true };
        locs = [...locs, created];
        return { status: 201, body: { data: created } };
      },
      [`GET ${BASE}/agency/meeting-rooms/availability*`]: { body: { date: "2026-12-11", timezone: "Asia/Jakarta", data: [] } },
      [`GET ${BASE}/agency/meeting-rooms*`]: { body: { data: [] } },
      [`GET ${BASE}/agency/users`]: () => ({ body: { data: users } }),
      [`POST ${BASE}/agency/users`]: () => {
        const created = {
          ...users[0]!,
          id: "usr-2",
          full_name: "Dewi Resepsionis",
          email: "dewi@diskominfo.go.id",
          role: "receptionist" as const,
        };
        users = [...users, created];
        return { status: 201, body: { data: created } };
      },
      [`GET ${BASE}/agency/settings`]: {
        body: {
          data: {
            ...AGENCY_DISKOMINFO,
            letterhead_json: { header_line_1: "PEMKOT", header_line_2: "DISKOMINFO", address: "Jl. Merdeka" },
            pii_retention_days: 365,
            is_active: true,
            updated_at: "2026-12-01T00:00:00Z",
          },
        },
      },
      [`PUT ${BASE}/agency/settings`]: (req) => {
        expect(req.body).toContain("180");
        return {
          body: {
            data: {
              ...AGENCY_DISKOMINFO,
              letterhead_json: { header_line_1: "PEMKOT", header_line_2: "DISKOMINFO", address: "Jl. Merdeka" },
              pii_retention_days: 180,
              is_active: true,
              updated_at: "2026-12-01T00:00:00Z",
            },
          },
        };
      },
    },
  });

  await crudApp.waitFor("id:nav-staff-toggle");
  for (const width of [360, 390, 768, 1024, 1440]) {
    await crudApp.setViewport(width, 900);
    const portal = crudApp.layout("id:nav-public")!;
    const menu = crudApp.layout("id:nav-staff-toggle")!;
    const avatar = crudApp.layout("id:header-profile-btn")!;
    expect(menu.clipped).toBe(false);
    if (width >= 768) {
      expect(Math.abs(menu.y - portal.y) <= 1).toBe(true);
      expect(Math.abs(menu.x + menu.width - avatar.x - avatar.width) <= 1).toBe(true);
    } else {
      expect(menu.y >= portal.y + portal.height).toBe(true);
    }
  }
  await crudApp.setViewport(1280, 900);
  await crudApp.press("id:nav-staff-toggle");
  await crudApp.waitFor("id:nav-admin");
  await crudApp.press("id:nav-admin");
  await crudApp.waitFor("id:admin-tab-depts");

  // Create Unit Kerja
  await crudApp.press("id:admin-tab-depts");
  await crudApp.press("id:admin-add-dept-btn");
  await crudApp.waitFor("id:admin-save-dept-btn");
  await crudApp.type("id:admin-dept-name-input", "Bidang Statistik");
  await crudApp.type("id:admin-dept-code-input", "STAT");
  await crudApp.press("id:admin-save-dept-btn");
  await crudApp.waitFor("text:Unit Kerja Bidang Statistik berhasil ditambahkan.");

  // Create Lokasi + PIN Kiosk
  await crudApp.press("id:admin-tab-locs");
  await crudApp.press("id:admin-add-loc-btn");
  await crudApp.waitFor("id:admin-save-loc-btn");
  await crudApp.type("id:admin-loc-name-input", "Pos Gerbang Timur");
  await crudApp.type("id:admin-loc-pin-input", "778899");
  await crudApp.press("id:admin-save-loc-btn");
  await crudApp.waitFor("text:Lokasi Pos Gerbang Timur berhasil ditambahkan.");

  // Create Pegawai
  await crudApp.press("id:admin-tab-users");
  await crudApp.press("id:admin-add-user-btn");
  await crudApp.waitFor("id:admin-save-user-btn");
  await crudApp.type("id:admin-user-name-input", "Dewi Resepsionis");
  await crudApp.type("id:admin-user-email-input", "dewi@diskominfo.go.id");
  await crudApp.type("id:admin-user-password-input", "PasswordKuat123!");
  await crudApp.press("id:admin-save-user-btn");
  await crudApp.waitFor("text:Pegawai Dewi Resepsionis berhasil ditambahkan.");

  // Save Settings (PII Retention)
  await crudApp.press("id:admin-tab-settings");
  await crudApp.waitFor("id:admin-save-settings-btn");
  await crudApp.clear("id:admin-retention-days");
  await crudApp.type("id:admin-retention-days", "180");
  await crudApp.press("id:admin-save-settings-btn");
  await crudApp.waitFor("text:Pengaturan OPD dan kop surat berhasil disimpan.");
});

test("survei IKM PermenPANRB 14/2017: tamu mengisi 9 unsur pasca check-out dan melihat mutu pelayanan", async () => {
  let submittedSurvey: Record<string, unknown> | null = null;

  const app = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-ikm-1" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/public/agencies`]: { body: { data: [AGENCY_DISKOMINFO] } },
      [`GET ${BASE}/public/visits/BJM-2026120999*`]: () => ({
        body: {
          data: makeVisit({ visit_code: "BJM-2026120999", status: "checked_out" }),
          agency: AGENCY_DISKOMINFO,
          department: { id: DEPT_SPBE.id, parent_id: null, name: DEPT_SPBE.name, code: DEPT_SPBE.code },
          location: { id: LOC_LOBI.id, name: LOC_LOBI.name, address: LOC_LOBI.address },
          meeting_room: null,
          host: { id: HOST_BUDI.id, department_id: DEPT_SPBE.id, full_name: HOST_BUDI.full_name, job_title: HOST_BUDI.job_title },
          members: [],
          events: [],
          can_confirm_reschedule: false,
          can_cancel: false,
          has_qr_pass: false,
          survey_eligible: true,
          survey: submittedSurvey,
        },
      }),
      [`POST ${BASE}/public/visits/BJM-2026120999/survey`]: (req) => {
        expect(req.body).toContain("Pelayanan sangat memuaskan");
        submittedSurvey = {
          id: "surv-1",
          u1_persyaratan: 4,
          u2_prosedur: 4,
          u3_waktu: 4,
          u4_biaya: 4,
          u5_produk: 4,
          u6_kompetensi: 4,
          u7_perilaku: 4,
          u8_pengaduan: 4,
          u9_sarana: 3,
          nrr_score: 3.8889,
          ikm_value: 97.22,
          service_grade: "A",
          service_label: "Sangat Baik",
          feedback_comment: "Pelayanan sangat memuaskan",
          submitted_channel: "web_tracking",
          submitted_at: "2026-12-11T08:00:00Z",
        };
        return {
          status: 201,
          body: {
            data: makeVisit({ visit_code: "BJM-2026120999", status: "checked_out" }),
            agency: AGENCY_DISKOMINFO,
            department: { id: DEPT_SPBE.id, parent_id: null, name: DEPT_SPBE.name, code: DEPT_SPBE.code },
            location: { id: LOC_LOBI.id, name: LOC_LOBI.name, address: LOC_LOBI.address },
            meeting_room: null,
            host: { id: HOST_BUDI.id, department_id: DEPT_SPBE.id, full_name: HOST_BUDI.full_name, job_title: HOST_BUDI.job_title },
            members: [],
            events: [],
            can_confirm_reschedule: false,
            can_cancel: false,
            has_qr_pass: false,
            survey_eligible: true,
            survey: submittedSurvey,
          },
        };
      },
    },
  });

  await app.press("id:nav-track");
  await app.waitFor("id:track-code-input");
  await app.press("id:track-lookup-btn");
  await app.waitFor("text:Masukkan kode kunjungan dan token pelacakan.");
  await app.type("id:track-code-input", "BJM-2026120999");
  await app.type("id:track-token-input", "tok-ikm-999");
  await app.press("id:track-lookup-btn");

  await app.waitFor("id:ikm-submit-btn");
  await app.press("id:ikm-u9_sarana-3");
  await app.type("id:ikm-comment-input", "Pelayanan sangat memuaskan");
  await app.press("id:ikm-submit-btn");

  await app.waitFor("text:Terima Kasih — Survei IKM Telah Tercatat");
  await app.waitFor("text:97.22 / 100");
});

test("manajemen ruang rapat dan protokol tamu VIP: CRUD admin OPD dan penetapan protokol TU", async () => {
  const ROOM_VIP = {
    id: "rrrrrrrr-1111-4111-8111-111111111111",
    agency_id: AGENCY_DISKOMINFO.id,
    location_id: LOC_LOBI.id,
    location_name: LOC_LOBI.name,
    name: "Ruang Jamuan VIP",
    code: "RR-VIP-01",
    floor_label: "Lantai 1",
    capacity: 8,
    facilities: ["Sofa Protokol", "Layar Presentasi"],
    is_vip_only: true,
    is_active: true,
    created_at: "2026-12-11T00:00:00Z",
    updated_at: "2026-12-11T00:00:00Z",
  };
  let rooms: Array<typeof ROOM_VIP> = [];
  let vipVisit = makeVisit({ status: "approved" });

  // Part 1: Admin OPD creates a VIP-only meeting room
  const adminApp = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-room-1" } },
      [`GET ${BASE}/auth/me`]: {
        body: {
          user: {
            id: "admin-1",
            agency_id: AGENCY_DISKOMINFO.id,
            department_id: null,
            role: "agency_admin",
            nip: "198601012010011005",
            email: "admin@diskominfo.go.id",
            full_name: "Admin Diskominfo",
            job_title: "Admin OPD",
            is_active: true,
            agency: {
              id: AGENCY_DISKOMINFO.id,
              slug: "diskominfo",
              name: AGENCY_DISKOMINFO.name,
              short_name: AGENCY_DISKOMINFO.short_name,
            },
          },
        },
      },
      [`GET ${BASE}/notifications*`]: { body: { data: [], unread_count: 0 } },
      [`GET ${BASE}/agency/reports/summary*`]: {
        body: {
          agency: { id: AGENCY_DISKOMINFO.id, slug: "diskominfo", name: AGENCY_DISKOMINFO.name, short_name: "DISKOMINFO" },
          period: { from: null, to: null, timezone: "Asia/Jakarta" },
          totals: { total_visits: 0, total_planned_guests: 0, total_actual_guests: 0, scheduled_count: 0, walk_in_count: 0, individual_count: 0, group_count: 0, approved_or_attended_count: 0, rejected_count: 0, approval_rate_percent: 0, auto_closed_unreported_count: 0, anonymized_count: 0 },
          ikm_summary: { respondent_count: 0, ikm_value: 0, service_grade: null, service_label: "Belum Ada Responden" },
          by_status: { submitted: 0, approved: 0, rejected: 0, rescheduled: 0, checked_in: 0, checked_out: 0, auto_closed_unreported: 0, cancelled: 0, expired: 0 },
          by_department: [], by_location: [], by_purpose_category: [], daily_series: [],
        },
      },
      [`GET ${BASE}/agency/reports/ikm*`]: {
        body: {
          agency: { id: AGENCY_DISKOMINFO.id, slug: "diskominfo", name: AGENCY_DISKOMINFO.name, short_name: "DISKOMINFO" },
          period: { from: null, to: null, timezone: "Asia/Jakarta" },
          respondent_count: 0, eligible_visit_count: 0, response_rate_percent: 0, nrr_weighted: 0, ikm_value: 0, service_grade: null, service_label: "Belum Ada Responden", elements: [], by_department: [], recent_feedbacks: [],
        },
      },
      [`GET ${BASE}/agency/visits*`]: { body: { data: [] } },
      [`GET ${BASE}/agency/departments*`]: { body: { data: [DEPT_SPBE] } },
      [`GET ${BASE}/agency/locations*`]: { body: { data: [LOC_LOBI] } },
      [`GET ${BASE}/agency/meeting-rooms/availability*`]: () => ({
        body: {
          date: "2026-12-11",
          timezone: "Asia/Jakarta",
          data: rooms.map((room) => ({ room, booked_slots: [] })),
        },
      }),
      [`GET ${BASE}/agency/meeting-rooms*`]: () => ({ body: { data: rooms } }),
      [`POST ${BASE}/agency/meeting-rooms`]: (req) => {
        expect(req.body).toContain("RR-VIP-01");
        rooms = [ROOM_VIP];
        return { status: 201, body: { data: ROOM_VIP } };
      },
      [`GET ${BASE}/agency/users`]: { body: { data: [] } },
      [`GET ${BASE}/agency/settings`]: {
        body: {
          data: {
            ...AGENCY_DISKOMINFO,
            letterhead_json: {},
            pii_retention_days: 365,
            is_active: true,
            updated_at: "2026-12-01T00:00:00Z",
          },
        },
      },
    },
  });

  await adminApp.waitFor("id:nav-staff-toggle");
  await adminApp.press("id:nav-staff-toggle");
  await adminApp.waitFor("id:nav-admin");
  await adminApp.press("id:nav-admin");
  await adminApp.waitFor("id:admin-tab-rooms");
  await adminApp.press("id:admin-tab-rooms");
  await adminApp.waitFor("id:admin-add-room-btn");
  await adminApp.press("id:admin-add-room-btn");
  await adminApp.waitFor("id:admin-save-room-btn");
  await adminApp.type("id:admin-room-code-input", "RR-VIP-01");
  await adminApp.type("id:admin-room-name-input", "Ruang Jamuan VIP");
  await adminApp.press("id:admin-save-room-btn");
  await adminApp.waitFor("text:Ruang Rapat Ruang Jamuan VIP berhasil ditambahkan.");

  // Part 2: TU / Approver sets VIP protocol & parking slot
  const tuApp = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-vip-1" } },
      [`GET ${BASE}/auth/me`]: {
        body: {
          user: {
            id: HOST_BUDI.id,
            agency_id: AGENCY_DISKOMINFO.id,
            department_id: DEPT_SPBE.id,
            role: "approver_host",
            nip: "198801012015011001",
            email: "budi.host@diskominfo.go.id",
            full_name: HOST_BUDI.full_name,
            job_title: HOST_BUDI.job_title,
            is_active: true,
            agency: {
              id: AGENCY_DISKOMINFO.id,
              slug: "diskominfo",
              name: AGENCY_DISKOMINFO.name,
              short_name: AGENCY_DISKOMINFO.short_name,
            },
          },
        },
      },
      [`GET ${BASE}/notifications*`]: { body: { data: [], unread_count: 0 } },
      [`GET ${BASE}/agency/departments*`]: { body: { data: [DEPT_SPBE] } },
      [`GET ${BASE}/agency/locations*`]: { body: { data: [LOC_LOBI] } },
      [`GET ${BASE}/agency/meeting-rooms*`]: { body: { data: [ROOM_VIP] } },
      [`GET ${BASE}/agency/hosts`]: { body: { data: [HOST_BUDI] } },
      [`GET ${BASE}/agency/settings`]: {
        body: {
          data: {
            ...AGENCY_DISKOMINFO,
            letterhead_json: {},
            pii_retention_days: 365,
            is_active: true,
            updated_at: "2026-12-01T00:00:00Z",
          },
        },
      },
      [`GET ${BASE}/agency/visits`]: () => ({ body: { data: [vipVisit] } }),
      [`GET ${BASE}/agency/visits?*`]: () => ({ body: { data: [vipVisit] } }),
      [`GET ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111`]: () => ({
        body: { data: vipVisit, members: [], events: [] },
      }),
      [`PATCH ${BASE}/agency/visits/vvvvvvvv-1111-4111-8111-111111111111/protocol`]: (req) => {
        expect(req.body).toContain("VIP-A1");
        vipVisit = makeVisit({
          status: "approved",
          is_vip: true,
          vip_tier: "vip_pimpinan",
          meeting_room_id: ROOM_VIP.id,
          parking_slot: "VIP-A1",
          protocol_notes: "Sambut di lobi utama.",
        });
        return { body: { data: vipVisit, members: [], events: [] } };
      },
    },
  });

  await tuApp.waitFor("id:nav-approvals");
  await tuApp.press("id:nav-approvals");
  await tuApp.waitFor("id:approver-action-protocol");
  await tuApp.press("id:approver-action-protocol");
  await tuApp.waitFor("id:approver-proto-vip-switch");
  await tuApp.press("id:approver-proto-vip-switch");
  await tuApp.waitFor("id:approver-proto-parking-input");
  await tuApp.type("id:approver-proto-parking-input", "VIP-A1");
  await tuApp.type("id:approver-proto-notes-input", "Sambut di lobi utama.");
  await tuApp.press("id:approver-save-protocol-btn");
  await tuApp.waitFor("text:Protokol VIP & Ruang Rapat untuk BJM-2026120101 berhasil diperbarui.");
});

test("SSO Banjarmasin Pintar: tombol masuk pegawai + pesan galat SSO dan isi otomatis tamu publik tanpa sesi staf", async () => {
  const ssoProvidersBody = {
    banjarmasin_pintar: {
      enabled: true,
      provider_name: "Banjarmasin Pintar",
      guest_autofill_enabled: true,
      staff_redirect_url: "/api/v1/auth/sso/banjarmasin-pintar/redirect?flow=staff_login",
      guest_autofill_redirect_url: "/api/v1/auth/sso/banjarmasin-pintar/redirect?flow=guest_autofill",
    },
  };

  // Part 1: Halaman /masuk menampilkan tombol SSO Banjarmasin Pintar & galat sso_error
  const loginApp = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    modules: {
      nsh: {
        "UrlScheme.url": "http://localhost:8789/masuk?sso_error=akun_tidak_terdaftar",
      },
    },
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-sso-1" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/auth/sso/providers`]: { body: ssoProvidersBody },
      [`GET ${BASE}/public/agencies`]: { body: { data: [AGENCY_DISKOMINFO] } },
    },
  });

  await loginApp.waitFor("id:login-sso-bp-btn");
  await loginApp.waitFor(
    "text:Akun SSO Anda belum terdaftar sebagai Pegawai/Admin pada Batamu. Hubungi Admin OPD untuk mendaftarkan NIP/email dinas Anda.",
  );
  expect(loginApp.texts()).toContain("Masuk dengan SSO Banjarmasin Pintar");

  // Part 2: Halaman /opd/diskominfo mengonsumsi tiket sso_autofill & mengisi formulir tamu tanpa sesi staf
  const guestApp = await open("./App.tsx", {
    platform: "web",
    width: 1280,
    height: 900,
    modules: {
      nsh: {
        "UrlScheme.url": "http://localhost:8789/opd/diskominfo?sso_autofill=ticket-demo-123",
      },
    },
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-sso-2" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/auth/sso/providers`]: { body: ssoProvidersBody },
      [`GET ${BASE}/public/agencies`]: { body: { data: [AGENCY_DISKOMINFO] } },
      [`GET ${BASE}/public/agencies/diskominfo`]: {
        body: {
          agency: AGENCY_DISKOMINFO,
          departments: [{ id: DEPT_SPBE.id, parent_id: null, name: DEPT_SPBE.name, code: DEPT_SPBE.code }],
          locations: [{ id: LOC_LOBI.id, name: LOC_LOBI.name, address: LOC_LOBI.address }],
          meeting_rooms: [],
          hosts: [{ id: HOST_BUDI.id, department_id: DEPT_SPBE.id, full_name: HOST_BUDI.full_name, job_title: HOST_BUDI.job_title }],
        },
      },
      [`POST ${BASE}/public/sso/autofill-consume`]: (req) => {
        expect(req.body).toContain("ticket-demo-123");
        return {
          body: {
            data: {
              visitor_name: "Siti Rahma",
              visitor_email: "siti@warga.banjarmasinkota.go.id",
              visitor_phone: "081234567890",
              visitor_origin: "Kelurahan Gadang",
              id_doc_type: "ktp",
              id_doc_number: "6371010101900001",
            },
          },
        };
      },
    },
  });

  await guestApp.waitFor("id:guest-sso-autofill-btn");
  await guestApp.waitFor(
    "text:Data profil Banjarmasin Pintar berhasil diisikan otomatis. Silakan periksa kembali dan centang persetujuan UU PDP.",
  );
  expect(guestApp.texts()).not.toContain("Antrean & Persetujuan");
  expect(guestApp.texts()).not.toContain("Admin OPD");
});

test("aplikasi native macOS: deep-link portaltamu://sso-callback & Pengaturan Server Backend API", async () => {
  const CUSTOM_BASE = "https://batamu.banjarmasinkota.go.id/api/v1";

  const macApp = await open("./App.tsx", {
    platform: "macos",
    width: 1280,
    height: 900,
    urlScheme: "portaltamu://sso-callback?route=/masuk&sso_error=gagal_verifikasi",
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-mac-1" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/auth/sso/providers`]: {
        body: {
          banjarmasin_pintar: {
            enabled: true,
            provider_name: "Banjarmasin Pintar",
            guest_autofill_enabled: true,
            staff_redirect_url: "/api/v1/auth/sso/banjarmasin-pintar/redirect?flow=staff_login",
            guest_autofill_redirect_url: "/api/v1/auth/sso/banjarmasin-pintar/redirect?flow=guest_autofill",
          },
        },
      },
      [`GET ${BASE}/public/agencies`]: { body: { data: [AGENCY_DISKOMINFO] } },
      [`GET ${CUSTOM_BASE}/health`]: {
        body: { status: "ok", service: "portal-tamu-digital", version: "0.2.0" },
      },
      [`GET ${CUSTOM_BASE}/auth/csrf`]: { body: { csrf_token: "csrf-custom-1" } },
      [`GET ${CUSTOM_BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
    },
  });

  // 1. Deep-link portaltamu://sso-callback mendarat di halaman login & menampilkan galat SSO
  await macApp.waitFor("text:Gagal memverifikasi token identitas ke server SSO Banjarmasin Pintar.");
  await macApp.waitFor("id:login-sso-bp-btn");

  // 2. Tombol Pengaturan Server tersedia pada platform native & memvalidasi URL kustom
  await macApp.waitFor("id:header-server-settings-btn");
  await macApp.press("id:header-server-settings-btn");
  await macApp.waitFor("id:server-settings-url-input");

  await macApp.clear("id:server-settings-url-input");
  await macApp.type("id:server-settings-url-input", "https://batamu.banjarmasinkota.go.id");
  await macApp.press("id:server-settings-test-btn");
  await macApp.waitFor("text:Terhubung ke portal-tamu-digital (status: ok, versi: 0.2.0).");

  await macApp.press("id:server-settings-save-btn");
  await macApp.waitUntil(() => macApp.storage()["portal_tamu.api_base_url"] === CUSTOM_BASE);
  expect(macApp.storage()["portal_tamu.api_base_url"]).toBe(CUSTOM_BASE);
});


test("Android: perbarui CSRF sekali saat sesi kedaluwarsa, jangan ulangi penolakan izin", async () => {
  let tokens = 0;
  let attempts = 0;
  const app = await open("./App.tsx", {
    platform: "android",
    network: {
      [`GET ${BASE}/auth/csrf`]: () => ({ body: { csrf_token: "token-" + ++tokens } }),
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/public/agencies`]: { body: { data: [] } },
      [`GET ${BASE}/auth/sso/providers`]: { body: { data: [] } },
      [`POST ${BASE}/auth/login`]: (req) => {
        attempts++;
        expect(headerValue(req.headers, "x-csrf-token")).toBe("token-" + attempts);
        return {
          status: 403,
          body: { message: attempts === 1 ? "CSRF token mismatch." : "Akses ditolak." },
        };
      },
    },
  });
  await app.press("id:header-login-btn");
  await app.type("id:login-email-input", "demo@example.test");
  await app.type("id:login-password-input", "data-uji");
  await app.press("id:login-submit-btn");
  await app.waitFor("text:Akses ditolak.");
  expect(tokens).toBe(2);
  expect(attempts).toBe(2);
});

test("tamu menampilkan kartu digital setelah check-in tanpa membuka browser", async () => {
  const app = await open("./App.tsx", {
    platform: "web",
    width: 390,
    height: 844,
    network: {
      [`GET ${BASE}/auth/csrf`]: { body: { csrf_token: "csrf-card" } },
      [`GET ${BASE}/auth/me`]: { status: 401, body: { message: "Guest" } },
      [`GET ${BASE}/public/agencies`]: { body: { data: [AGENCY_DISKOMINFO] } },
      [`GET ${BASE}/public/visits/BJM-2026120101*`]: {
        body: {
          data: makeVisit({ status: "checked_in", visitor_badge_number: "KT-042", checked_in_at: "2026-12-14T01:15:00Z" }),
          agency: AGENCY_DISKOMINFO,
          department: DEPT_SPBE,
          members: [],
          events: [],
          has_qr_pass: true,
        },
      },
    },
  });
  await app.press("id:nav-track");
  await app.type("id:track-code-input", "BJM-2026120101");
  await app.type("id:track-token-input", "tok-card");
  await app.press("id:track-lookup-btn");
  await app.waitFor("text:KARTU TAMU DIGITAL");
  await app.waitFor("text:Nomor kartu · KT-042");
  await app.waitFor("text:Berlaku hingga check-out");
  await app.waitFor("id:digital-card-portrait");
  await app.setViewport(844, 390);
  await app.waitFor("id:digital-card-landscape");
  await app.waitFor("text:BJM-2026120101");
  await app.setViewport(390, 844);
  await app.waitFor("id:digital-card-portrait");
  expect(app.openedUrls()).toEqual([]);
});
