// Fake PC status for design previews and the theme check. Not shipped.
export function status(NOW, qr) {
  const day = 86400_000;
  const ab = (id, label, risky) => ({ id, label, risky });
  return {
    pc_name: "Studio PC", version: "0.1.1", boot: NOW - 3 * 3600_000, port: 7443,
    urls: ["https://192.168.1.24:7443", "https://studio-pc.local:7443"],
    fingerprint: "7F3A-91C2", cert_sha256: "7f3a91c2 5be04d18 a6c2e9f1 30bd7a44 e18c6f02 9d55b7a1 c3e20f8b 64aa1d97",
    obs: { enabled: true, port: 4455, has_password: true, status: { state: "connected", streaming: false, recording: true, scene: "Main", scenes: ["Main", "Chat"] } },
    paused: false, allow_vpn: false, trusted_subnets: ["192.168.1.0/24"],
    trustable: [{ iface: "Wi-Fi", ip: "192.168.1.24", subnet: "192.168.1.0/24", trusted: true }],
    offer: { expires_at: NOW + 252_000, links: [{ url: "https://192.168.1.24:7443/pair#t=Xq81mZr2kP0aVf7LwB3n", svg: qr }, { url: "https://studio-pc.local:7443/pair#t=Xq81mZr2kP0aVf7LwB3n", svg: qr }] },
    pending: [], approvals: [],
    devices: [
      { id: "d1", name: "Galaxy A54", user_agent: "Chrome 131 on Android 14", paired_at: NOW - 9 * day, last_seen: NOW, last_ip: "192.168.1.41", online: true, grants: {} },
      { id: "d2", name: "iPad (kitchen)", user_agent: "Safari 18 on iPadOS 18", paired_at: NOW - 30 * day, last_seen: NOW, last_ip: "192.168.1.52", online: true, grants: { media: "allow" } },
      { id: "d3", name: "Old Pixel 3", user_agent: "Chrome 120 on Android 12", paired_at: NOW - 60 * day, last_seen: NOW - 2 * day, last_ip: "192.168.1.63", online: false, grants: {} },
    ],
    abilities: [ab("media", "Media keys", false), ab("launch", "Open apps", true), ab("power", "Sleep and shut down", true)],
    server_time: NOW,
  };
}

/** Fake permissions of a Mac where the user skipped one and one is unasked. */
export const permissions = (seen = true) => ({
  os: "macos", listed_as: "dockmo", seen, lost: [],
  items: [
    { id: "input", state: "missing", can_open: true },
    { id: "music", state: "ask", can_open: true },
    { id: "firewall", state: "granted", note: "off", can_open: true },
    { id: "local_network", state: "unknown", can_open: true },
  ],
});
