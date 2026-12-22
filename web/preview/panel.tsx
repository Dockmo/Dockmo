// Phone dock preview with sample data: preview/panel.html?look=haze&theme=dark
import { render } from "preact";
import { conn, data, layout, pcName, pingMs } from "../panel/connection.ts";
import { Dock } from "../panel/dock.tsx";
import { sampleData, sampleLayout } from "./fixtures.ts";

const q = new URLSearchParams(location.search);
pcName.value = "Studio PC";
pingMs.value = 4;
conn.value = { kind: "connected" };
layout.value = sampleLayout(q.get("look") ?? "haze", q.get("theme") ?? "dark");
data.value = sampleData;
render(<Dock />, document.getElementById("app")!);
