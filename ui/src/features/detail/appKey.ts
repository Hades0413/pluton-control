/**
 * Las claves de Google de los archivos de configuración de Firebase identifican la app y son públicas por diseño, salvo
 * que den acceso a otras API: el consejo general de rotar y revocar no vale sin mirarlo antes.
 */
const FIREBASE_FILES = ['google-services.json', 'googleservice-info.plist'];

export function isAppKey(secretType: string, path: string | null): boolean {
  const file = path?.split('/').at(-1)?.toLowerCase();
  return (
    file !== undefined && FIREBASE_FILES.includes(file) && /google.*api.?key/i.test(secretType)
  );
}
