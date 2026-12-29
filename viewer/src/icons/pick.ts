/** Picks the icon of an entry from what it is. A look is a drawing and its hue, such as `part blue`. */
import type { Kind, Member } from "../api.ts";
import { patterns, wearers } from "./classIcons.ts";
import { drawings, shapes, type Drawing } from "./phosphor.ts";

export type Look = `${string} ${string}`;
export interface Known {
  /** The class itself, then what it inherits from. */
  chain?: string[];
  tags?: string[];
  /** The folder of a guide. */
  group?: string;
}

/** The mark of this app stands for its own export format. */
const OWN: Record<string, Drawing> = { vision: ["M26.7 48H80L128 149.3 176 48H229.3L144 213.3H112z"] };

/** The outline of a picture, then the area behind it. */
export const shapeOf = (look: Look): Drawing => {
  const name = look.split(" ")[0];
  return OWN[name] ?? drawings[name] ?? shapes[name];
};

const worn = new Map(Object.entries(wearers).flatMap(([look, names]) => names.split(" ").map((name) => [name, look as Look] as const)));
const guesses = patterns.map(([pattern, shape, hue]) => [new RegExp(pattern), `${shape} ${hue}` as Look] as const);

/** Branches the class icons draw only through their members. */
const BRANCHES: Record<string, Look> = {
  BasePart: "part blue", LayerCollector: "screen cyan", GuiObject: "frame cyan", GuiBase2d: "frame cyan", GuiBase3d: "highlight pink", UIComponent: "corner cyan", BasePlayerGui: "screen cyan",
  LuaSourceContainer: "script blue", Light: "bulb yellow", Constraint: "joint green", JointInstance: "weld green", BodyMover: "force red", SensorBase: "sensor green", ControllerBase: "gamepad yellow", Controller: "gamepad yellow",
  DataModelMesh: "mesh purple", BaseWrap: "wrap purple", AnimationClip: "keyframes pink", ValueBase: "v-any green", BaseRemoteEvent: "event yellow", CharacterAppearance: "shirt pink", FaceInstance: "decal green",
  GlobalDataStore: "database grey", Pages: "database grey", Capture: "camera grey", BaseImportData: "download grey", BackpackItem: "tool orange", WorldRoot: "globe cyan", InstanceAdornment: "highlight pink",
};
const TOO_WIDE = new Set(["Object", "Instance", "PVInstance"]);

/** The class, what it inherits from, the words of its name, and last the general icon of a service or an object. */
function lookOfClass(name: string, { chain = [], tags }: Known): Look {
  for (const it of [name, ...chain]) {
    const look = (it === name || !TOO_WIDE.has(it)) && (worn.get(it) ?? BRANCHES[it]);
    if (look) return look;
  }
  return guesses.find(([words]) => words.test(name))?.[1] ?? (tags?.includes("Service") ? "service grey" : "object grey");
}

const DATATYPES: [RegExp, Look][] = [
  [/^Vector/, "v-vector green"], [/^(CFrame|Axes)$/, "v-frame green"], [/^ColorSequence/, "gradient cyan"], [/^Color3$/, "v-color green"], [/^BrickColor$/, "v-brick-color green"],
  [/^NumberSequence|CurveKey$/, "curve pink"], [/^NumberRange$/, "v-range green"], [/^UDim/, "scale cyan"], [/^Rect$/, "frame cyan"], [/^Ray(cast(Result))?$/, "v-ray green"], [/Params$/, "settings grey"],
  [/^Region/, "focus grey"], [/^Faces$/, "part blue"], [/^DateTime$/, "clock grey"], [/^Font$/, "text cyan"], [/^Random$/, "dice grey"], [/^TweenInfo$/, "velocity pink"], [/^RBXScript/, "event event"],
  [/^Enum/, "choices enum"], [/^PhysicalProperties$/, "magnet grey"], [/^Path/, "route grey"], [/^(Secret|SecurityCapabilities)$/, "lock grey"], [/^Content$/, "image cyan"], [/^(SharedTable|Collection)$/, "table cyan"],
  [/^Instance/, "object grey"], [/^User$/, "person cyan"], [/^DockWidget/, "screen cyan"], [/^AdReward$/, "bag grey"],
];
const LIBRARIES: Record<string, Look> = {
  math: "math grey", string: "v-string grey", table: "table grey", task: "clock grey", coroutine: "function-local grey", buffer: "bytes grey", bit32: "v-binary grey", utf8: "language grey", debug: "bug grey", os: "screen grey", vector: "v-vector grey",
};
const GUIDES: [RegExp, Look][] = [
  [/^(scripting|luau)$/, "script blue"], [/^(art|assets|creation|resources)$/, "stroke cyan"], [/^physics$/, "magnet red"], [/^ui$/, "frame cyan"], [/^(production|matchmaking|discovery.*)$/, "chart grey"],
  [/^(marketplace|creator-rewards|creator-programs|affiliates|ip-licensing|monetization)$/, "bag yellow"], [/^(tutorials|education|videos|get-started|onboarding|projects)$/, "learn grey"], [/^cloud/, "server grey"],
  [/^(assistant|ai|generative-AI)$/, "sparkles orange"], [/^studio$/, "settings grey"], [/^animation$/, "animation pink"], [/^chat$/, "chat green"], [/^(sound|audio)$/, "sound pink"], [/^(parts|workspace)$/, "part blue"],
  [/^environment$/, "terrain green"], [/^effects$/, "sparkles orange"], [/^input$/, "gamepad yellow"], [/^(players|characters|avatar.*)$/, "person cyan"], [/^performance-optimization$/, "gauge grey"],
];

export type AnyKind = Kind | Member["kind"] | "member" | "enumItem";
const KINDS: Record<AnyKind, Look> = {
  class: "object grey", enum: "choices enum", datatype: "braces type", library: "library grey", global: "globe grey", guide: "book grey",
  property: "property property", member: "property property", method: "method function", function: "method function", event: "event event",
  callback: "callback callback", constructor: "create type", constant: "constant enum", enumItem: "item enum",
};

const first = (name: string, rules: [RegExp, Look][]) => rules.find(([words]) => words.test(name))?.[1];

export function lookOf(kind: AnyKind, name = "", known: Known = {}): Look {
  if (kind === "class") return lookOfClass(name, known);
  if (kind === "datatype") return first(name, DATATYPES) ?? KINDS.datatype;
  if (kind === "library") return LIBRARIES[name] ?? KINDS.library;
  if (kind === "guide") return first(known.group ?? "", GUIDES) ?? KINDS.guide;
  return KINDS[kind];
}
