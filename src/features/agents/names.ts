// Suggested names for new agents, such as "brisk-otter".

const ADJECTIVES = [
  "amber", "bold", "brave", "bright", "brisk", "calm", "clever", "cosmic", "crisp", "curious",
  "daring", "eager", "fleet", "gentle", "golden", "happy", "humble", "keen", "kind", "lively",
  "lucid", "lunar", "mellow", "merry", "nimble", "noble", "patient", "plucky", "quick", "quiet",
  "rapid", "rustic", "sage", "silver", "steady", "sunny", "swift", "tidy", "vivid", "witty",
];

const NOUNS = [
  "badger", "beacon", "bison", "brook", "cedar", "comet", "condor", "coral", "cricket", "dolphin",
  "ember", "falcon", "ferret", "fjord", "gecko", "glacier", "harbor", "heron", "ibis", "jaguar",
  "kestrel", "lantern", "lemur", "lynx", "maple", "marten", "meadow", "newt", "orca", "osprey",
  "otter", "panda", "pine", "quail", "raven", "river", "sparrow", "tiger", "walrus", "willow",
];

const MAX_ATTEMPTS = 20;

/** Avoids `taken` when it can. Names needn't be unique, so a repeat after that is harmless. */
export function randomAgentName(taken: Iterable<string>, random: () => number = Math.random): string {
  const used = new Set(taken);
  const pick = (words: string[]) => words[Math.floor(random() * words.length)];
  const next = () => `${pick(ADJECTIVES)}-${pick(NOUNS)}`;
  let name = next();
  for (let attempt = 1; used.has(name) && attempt < MAX_ATTEMPTS; attempt++) name = next();
  return name;
}
