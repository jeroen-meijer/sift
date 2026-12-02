export function releaseNotes(changelog: string, version: string): string {
  const lines = changelog.split(/\r?\n/);
  const heading = `## ${version}`;
  const start = lines.indexOf(heading);
  if (start === -1) throw new Error(`CHANGELOG.md has no ${heading} section`);

  const remaining = lines.slice(start + 1);
  const end = remaining.findIndex((line) => line.startsWith("## "));
  const notes = (end === -1 ? remaining : remaining.slice(0, end)).join("\n").trim();
  if (!notes) throw new Error(`CHANGELOG.md has no release notes under ${heading}`);
  return notes;
}
