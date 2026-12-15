export const gateway: string;
/** 0: denied; 1: dashboard; 2: single device subdomain. */
export function classify(url: string): number;
