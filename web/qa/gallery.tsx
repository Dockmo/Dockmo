// Every widget kind on one page, with sample data. Theme check only.
// qa/gallery.html?look=haze&theme=dark&hc=1&lite=1
import { render } from "preact";
import { conn, data, layout, pcName, pingMs } from "../panel/connection.ts";
import { Dock } from "../panel/dock.tsx";
import { WIDGETS } from "../panel/widgets.tsx";
import { QA_DATA, galleryLayout } from "./fixtures.ts";

const q = new URLSearchParams(location.search);
if (q.get("lite")) document.documentElement.classList.add("lite");
pcName.value = "Studio PC";
pingMs.value = 4;
conn.value = { kind: "connected" };
layout.value = galleryLayout(Object.keys(WIDGETS), q.get("look") ?? "haze", q.get("theme") ?? "dark", q.get("hc") === "1");
data.value = QA_DATA;
(window as unknown as { __kinds: string[] }).__kinds = Object.keys(WIDGETS);
render(<Dock />, document.getElementById("app")!);
