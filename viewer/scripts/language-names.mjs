// Writes what each language calls itself and the parts of the world. Browsers know few of these names, Node knows most:
//   node scripts/language-names.mjs   after a language was added
import { readdirSync, readFileSync, writeFileSync } from "node:fs";

const folder = new URL("../src/language/strings/", import.meta.url);
const read = (name) => JSON.parse(readFileSync(new URL(name, folder), "utf8"));
const LISTS = ["catalog.json", "rough.json", "names.json"];
const codes = readdirSync(folder).filter((f) => f.endsWith(".json") && !LISTS.includes(f)).map((f) => f.slice(0, -5));
const REGIONS = { Europe: "150", Americas: "019", "Western Asia": "145", "Northern Africa": "015", "Sub-Saharan Africa": "202", "Central Asia": "143", "Southern Asia": "034", "Eastern Asia": "030", "Southeast Asia": "035", Oceania: "009" };

/** Names Node does not have. */
const OWN = {
  ace: "Acèh", "ace-Arab": "بهسا اچيه", acm: "عراقي", acq: "تعزي عدني", aeb: "تونسي", apc: "شامي", ak: "Akan", ary: "الدارجة", arz: "مصري", awa: "अवधी", ay: "Aymar aru", azb: "تۆرکجه",
  ban: "Basa Bali", bjn: "Bahasa Banjar", "bjn-Arab": "بهاس بنجر", bug: "Basa Ugi", ceb: "Cebuano", cjk: "Chokwe", crh: "Qırımtatarca", din: "Thuɔŋjäŋ", dyu: "Julakan", eo: "Esperanto", fj: "Na Vosa Vakaviti", fon: "Fɔngbè",
  gn: "Avañe'ẽ", ht: "Kreyòl ayisyen", ha: "Hausa", hne: "छत्तीसगढ़ी", ig: "Igbo", ilo: "Ilokano", kac: "Jinghpaw", kr: "Kanuri", "kr-Arab": "كَنُرِيِه", kbp: "Kabɩyɛ", kmb: "Kimbundu", kg: "Kikongo", li: "Limburgs", lmo: "Lombard", ltg: "Latgalīšu",
  lua: "Tshiluba", lus: "Mizo ṭawng", mag: "मगही", min: "Baso Minangkabau", mg: "Malagasy", mos: "Mooré", mi: "Māori", ny: "Chichewa", pag: "Pangasinan", pap: "Papiamentu", sm: "Gagana Samoa", ss: "SiSwati", taq: "Tamasheq", "taq-Tfng": "ⵜⴰⵎⴰⵌⴰⵆ",
  tpi: "Tok Pisin", ts: "Xitsonga", tum: "Chitumbuka", umb: "Umbundu", war: "Winaray", wo: "Wolof", af: "Afrikaans", tl: "Filipino", ast: "Asturianu", ba: "Башҡорт теле",
};
const ENGLISH = { acm: "Iraqi Arabic", acq: "Yemeni Arabic", apc: "Levantine Arabic", azb: "South Azerbaijani", cjk: "Chokwe", hne: "Chhattisgarhi", kbp: "Kabiye", taq: "Tamasheq", "taq-Tfng": "Tamasheq (Tifinagh)", "fa-AF": "Dari" };

const name = (code, shown, type) => {
  try {
    return new Intl.DisplayNames([shown], { type, fallback: "none" }).of(code);
  } catch {
    return undefined;
  }
};
const missing = [];
const names = {};
for (const code of ["en", ...codes].sort()) {
  const english = ENGLISH[code] ?? name(code, "en", "language");
  const own = OWN[code] ?? name(code, code, "language");
  if (!english || !own) missing.push(code);
  names[code] = [own ?? "", english ?? ""];
}
writeFileSync(new URL("names.json", folder), `${JSON.stringify(names).replaceAll("],", "],\n")}\n`);
for (const code of codes) {
  const texts = read(`${code}.json`);
  // A language Node does not know answers in its own default, which would be wrong here.
  const known = Intl.DisplayNames.supportedLocalesOf([code]).length > 0;
  for (const [text, number] of Object.entries(REGIONS)) {
    const shown = known ? name(number, code, "region") : undefined;
    if (shown) texts[text] = shown;
    else delete texts[text];
  }
  writeFileSync(new URL(`${code}.json`, folder), `${JSON.stringify(texts, null, 1)}\n`);
}
console.log(`${codes.length} languages, without a name: ${missing.join(" ") || "none"}`);
