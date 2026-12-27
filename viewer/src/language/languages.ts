/** Which languages there are, how they are called and which one fits. No DOM. */

/** Languages of the interface that a small model made, so they can have wrong words. */
import rough from "./strings/rough.json" with { type: "json" };
import names from "./strings/names.json" with { type: "json" };

const RTL = new Set("acm acq aeb apc ar ars ary arz azb ckb fa fa-AF he ks ps sd ug ur yi".split(" "));
export const isRtl = (code: string) => RTL.has(code) || code.endsWith("-Arab");
export const isRough = (code: string) => (rough as string[]).includes(code);

/** The language for a list such as ["pt-BR", "en"]. English when none of it is known. */
export function pickLanguage(wanted: readonly string[], known: readonly string[]): string {
  for (const tag of wanted) {
    const [base, ...rest] = tag.split("-");
    if (base === "en") return "en";
    if (base === "zh") return /^(hant|tw|hk|mo)$/i.test(rest[0] ?? "") ? "zh-Hant" : "zh-Hans";
    const code = ({ no: "nb", nn: "nb", fil: "tl", iw: "he", in: "id" } as Record<string, string>)[base] ?? base;
    if (known.includes(code)) return code;
  }
  return "en";
}

export interface Named {
  code: string;
  /** The language in its own words. */
  own: string;
  english: string;
}
export function named(code: string): Named {
  const [own, english] = (names as unknown as Record<string, [string, string]>)[code] ?? [code, code];
  return { code, english, own: own[0].toLocaleUpperCase() + own.slice(1) };
}

/** Where most speakers live. */
const REGIONS: [name: string, codes: string][] = [
  ["Europe", "ast ba be bg bs ca crh cs cy da de el en eo es et eu fi fo fr fur ga gd gl hr hu is it lb li lij lmo lt ltg lv mk mt nb nl nn oc pl pt ro ru sc scn sk sl sq sr sv szl tt uk vec yi"],
  ["Americas", "ay gn ht pap qu"],
  ["Western Asia", "acm acq apc ar ars az ckb he hy ka ku tr"],
  ["Northern Africa", "aeb ary arz kab taq taq-Tfng tzm"],
  ["Sub-Saharan Africa", "af ak am bem bm cjk din dyu ee ff fon ha ig kam kbp kea kg ki kmb kr kr-Arab lg ln lua luo mg mos nso nus ny om rn rw sg sn so ss st sw ti tn ts tum umb wo xh yo zu"],
  ["Central Asia", "kk ky tg tk ug uz"],
  ["Southern Asia", "as awa azb bho bn dz fa fa-AF gu hi hne kn ks ks-Deva mag mai ml mni mr ne or pa ps sa sat sd si ta te ur"],
  ["Eastern Asia", "bo ja ko mn yue zh-Hans zh-Hant"],
  ["Southeast Asia", "ace ace-Arab ban bjn bjn-Arab bug ceb id ilo jv kac km lo lus min ms my pag shn su th tl vi war"],
  ["Oceania", "fj mi sm tpi"],
];
/** The languages by region, in the order of the list. */
export const byRegion = <T extends { code: string }>(list: readonly T[]): { name: string; list: T[] }[] =>
  REGIONS.map(([name, codes]) => {
    const here = new Set(codes.split(" "));
    return { name, list: list.filter((it) => here.has(it.code)) };
  }).filter((region) => region.list.length);

const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
export const matches = (it: Named, wanted: string) => {
  const q = plain(wanted.trim());
  return !q || [it.own, it.english, it.code].some((text) => plain(text).includes(q));
};
