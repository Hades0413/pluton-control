/** Para buscar sin que importen las tildes ni las mayúsculas. */
export const fold = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
