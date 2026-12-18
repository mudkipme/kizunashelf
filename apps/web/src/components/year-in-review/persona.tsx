import type { MessageDescriptor } from "@lingui/core";
import { msg } from "@lingui/core/macro";

import type { Persona } from "@/lib/year-in-review";

/** The persona's name and one line about it. Copy lives here, the scoring in
 * `lib/year-in-review`. */
export const PERSONA_COPY: Record<Persona, { title: MessageDescriptor; line: MessageDescriptor }> =
  {
    binger: {
      title: msg`The Binger`,
      line: msg`Once you start something, one episode is never enough.`,
    },
    completionist: {
      title: msg`The Completionist`,
      line: msg`You finish what you start — and you started a lot.`,
    },
    chronicler: {
      title: msg`The Chronicler`,
      line: msg`Your journal kept pace with everything you watched, read and played.`,
    },
    explorer: {
      title: msg`The Explorer`,
      line: msg`You roamed every corner of your shelf.`,
    },
    timeTraveler: {
      title: msg`The Time Traveler`,
      line: msg`You spent the year in the archives, digging up classics.`,
    },
    trendsetter: {
      title: msg`The Trendsetter`,
      line: msg`You kept up with the new, right as it came out.`,
    },
    devotee: {
      title: msg`The Devotee`,
      line: msg`Day after day, you showed up.`,
    },
    curator: {
      title: msg`The Curator`,
      line: msg`A considered year, every entry chosen with care.`,
    },
  };
