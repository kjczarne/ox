import assert from "node:assert/strict";
import { test } from "node:test";
import { bareName, formatHours, parseHours, personChoices, splitNames, withoutFields } from "../../src/plugins/team/model.ts";
import { sourceLine, whoLine } from "../../src/plugins/timeline/dates.ts";
import type { Member } from "../../src/types.ts";

const member = (name: string, more: Partial<Member> = {}): Member => ({ name, color: "", aliases: [], github: "", email: "", team: "", capacity: "", away: [], me: false, ...more });

test("names split at commas, keeping links whole, as the core splits them", () => {
  assert.deepEqual(splitNames("Jane, [[Joe, Bloggs]] ; Pat"), ["Jane", "[[Joe, Bloggs]]", "Pat"]);
  assert.deepEqual(splitNames(" , "), []);
  assert.equal(bareName("[[People/Jane Doe|J]]"), "Jane Doe");
  assert.equal(bareName("@janedoe"), "janedoe");
});

test("estimates read as hours, as the core reads them", () => {
  assert.equal(parseHours("4h"), 4);
  assert.equal(parseHours("90m"), 1.5);
  assert.equal(parseHours("1.5d"), 12);
  assert.equal(parseHours("1d 2h"), 10);
  assert.equal(parseHours("1d", 7.5), 7.5);
  assert.equal(parseHours("3"), 3);
  assert.equal(parseHours("90min"), 1.5);
  for (const bad of ["", "soon", "4x", "1d soon", "h"]) assert.equal(parseHours(bad), null, bad);
  assert.equal(formatHours(0.5), "30m");
  assert.equal(formatHours(4), "4h");
  assert.equal(formatHours(1.25), "1.3h");
});

test("the person picker lists me first, then by free hours, then the typed name and nobody", () => {
  const people = [member("Ann", { team: "Apps" }), member("Jane Doe", { me: true, aliases: ["JD"] }), member("Zed")];
  const free = new Map([
    ["Ann", 2],
    ["Zed", 10],
  ]);
  assert.deepEqual(
    personChoices(people, "Jane Doe", "", free).map((c) => c.name),
    ["Jane Doe", "Zed", "Ann", ""],
  );
  const c = personChoices(people, "Jane Doe", "", free, ["Zed"]);
  assert.equal(c[1].hint, "assigned · 10h free");
  assert.equal(c[0].label, "Jane Doe (me)");
  // By alias, team or a part of the name; a name nobody has is offered as typed.
  assert.deepEqual(personChoices(people, "Jane Doe", "jd").map((c) => c.name), ["Jane Doe", "jd"]);
  assert.deepEqual(personChoices(people, "Jane Doe", "apps").map((c) => c.name), ["Ann", "apps"]);
  assert.deepEqual(personChoices(people, "", "Pat Smith").map((c) => c.label), ["Pat Smith"]);
  // Me from Git, when the roster does not have me.
  assert.equal(personChoices([member("Ann")], "Joe", "")[0].label, "Joe (me)");
});

test("fields shown as chips leave the description", () => {
  assert.equal(withoutFields("Draft [project:: Atlas] the brief (epic:: [[Login]])", [
    { key: "project", value: "Atlas" },
    { key: "epic", value: "[[Login]]" },
  ]), "Draft the brief");
  assert.equal(withoutFields("Plain", undefined), "Plain");
});

test("the Deadlines view's filters for people and sources", () => {
  assert.equal(whoLine(""), "");
  assert.equal(whoLine("me"), "assignee is me");
  assert.equal(whoLine("team:Platform"), "assignee in team Platform");
  assert.equal(whoLine("person:Jane Doe"), "assignee is Jane Doe");
  const all = ["github:an-org/5", "github:search/Reviews"];
  assert.equal(sourceLine(false, [], all), "");
  assert.equal(sourceLine(true, [], all), "source is any");
  assert.equal(sourceLine(true, ["github:search/Reviews"], all), "(source is notes) OR (source is github:an-org/5)");
  assert.equal(sourceLine(true, all, all), "");
});

test("the Team tab's cells, triage and steps", async () => {
  const m = await import("../../src/plugins/team/model.ts");
  assert.equal(m.loadLevel({ capacity: 30, load: 10 }), "free");
  assert.equal(m.loadLevel({ capacity: 30, load: 25.5 }), "full");
  assert.equal(m.loadLevel({ capacity: 30, load: 31 }), "over");
  assert.equal(m.loadLevel({ capacity: 0, load: 2 }), "over");
  assert.equal(m.loadLevel({ capacity: 0, load: 0 }), "none");
  assert.equal(m.loadPercent({ capacity: 30, load: 45 }), 100);
  assert.equal(m.loadPercent({ capacity: 40, load: 10 }), 25);
  assert.equal(m.hoursText(12), "12");
  assert.equal(m.hoursText(2.46), "2.5");
  assert.deepEqual(
    m.byTeam([
      { name: "Ann", team: "Apps", me: true, cells: [], backlog: 0, backlog_tasks: [] },
      { name: "Bo", team: "Ops", me: false, cells: [], backlog: 0, backlog_tasks: [] },
      { name: "Cy", team: "apps", me: false, cells: [], backlog: 0, backlog_tasks: [] },
    ]).map((g) => [g.team, g.rows.map((r) => r.name)]),
    [["Apps", ["Ann", "Cy"]], ["Ops", ["Bo"]]],
  );
  const t = (key: string, more: Record<string, unknown>) => ({ key, description: key, assignees: [], priority: "none", estimate: null, due: null, plan_hours: 2, estimated: false, ...more }) as any;
  const list = m.triage([
    t("full", { assignees: ["Ann"], priority: "high", estimate: "2h", due: "2026-12-20" }),
    t("bare", {}),
    t("some", { assignees: ["Ann"], due: "2026-12-19" }),
  ]);
  assert.deepEqual(list.map((x) => [x.task.key, x.missing]), [["bare", ["assignee", "priority", "estimate", "due"]], ["some", ["priority", "estimate"]]]);
  assert.equal(m.stepPriority("none", 1), "medium");
  assert.equal(m.stepPriority("highest", 1), "highest");
  assert.equal(m.stepPriority(undefined, -1), "low");
  assert.equal(m.addDays("2026-12-31", 1), "2027-01-01");
  assert.equal(m.addDays("2026-03-01", -1), "2026-02-28");
});
