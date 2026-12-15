export function pin(ip: string): number;
/** 0: denied; 1: dashboard; 2: pinned relay origin. */
export function classify(url: string): number;
