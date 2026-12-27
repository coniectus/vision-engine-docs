/** Linux permits a backslash inside a file name. */
export function libraryFolder(linux: boolean, path: string): string {
  return linux ? path.slice(0, path.lastIndexOf("/")) || "/" : path.replace(/[/\\][^/\\]+$/, "");
}

export function updateAction(linux: boolean, installed: boolean | undefined, manual: boolean | undefined, fresh: boolean, ready: boolean) {
  if (manual) return "manual";
  if (linux && installed === undefined) return "loading";
  if (linux && !installed) return "manual";
  if (!fresh) return "look";
  if (!installed) return "page";
  return ready ? "install" : "download";
}
