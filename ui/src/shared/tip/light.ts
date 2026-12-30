import type { V3 } from "../space.ts";

/** A soft lamp: where it is, seen from Tip's feet, and what arrives of it. Of all but the main one only the direction counts. */
export interface Beam { at: V3; colour: V3 }
/** What shines on Tip in a scene, and the sky below and above him. */
export interface Light { key: Beam; rim: Beam; lamp: Beam; fill: Beam; sun: Beam; under: V3; over: V3 }
