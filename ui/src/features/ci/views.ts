export const CI_VIEW_KEY = 'ci.view';
export const CI_VIEWS = ['runs', 'branches', 'deployments'] as const;
export type CiView = (typeof CI_VIEWS)[number];
