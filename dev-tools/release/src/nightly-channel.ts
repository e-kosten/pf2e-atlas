import { nightlyRef } from './release-data.js';

const releases = 'https://github.com/e-kosten/pf2e-atlas/releases/tag/';
const currentLabel = 'Dated release notes and checksums';
const previousLabel = 'Previous verified Nightly';

export function nightlyLink(tag: string, previous = false): string {
  return '[' + (previous ? previousLabel : currentLabel) + '](' + releases + tag + ')';
}

export function channelTargets(body = ''): { current?: string; previous?: string } {
  const target = (label: string): string | undefined => {
    const prefix = '[' + label + '](' + releases;
    const lines = body.split(/\r?\n/).filter((line) => line.startsWith(prefix));
    if (lines.length !== 1 || !lines[0].endsWith(')')) return undefined;
    const tag = lines[0].slice(prefix.length, -1);
    return nightlyRef.test(tag) ? tag : undefined;
  };
  return { current: target(currentLabel), previous: target(previousLabel) };
}

export function previousNightly(tag: string, pointer: string | undefined, body?: string): string | undefined {
  if (!pointer) return undefined;
  if (pointer !== tag) return pointer;
  const { current, previous } = channelTargets(body);
  // A retry after a successful pointer upload may still see the outgoing channel notes.
  const recorded = current === tag ? previous : current;
  return recorded && recorded < tag ? recorded : undefined;
}
