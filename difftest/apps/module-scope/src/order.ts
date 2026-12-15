// What runs when: constructors, field initializers and static initializers note it.
export const ORDER: string[] = [];

export function note(entry: string): string {
  ORDER.push(entry);
  return entry;
}
