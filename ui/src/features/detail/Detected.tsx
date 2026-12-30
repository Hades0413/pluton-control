import { useTranslation } from 'react-i18next';
import { Age } from '../../components/Age';

/** Desde cuándo está, mientras llega lo demás o si no se puede leer. */
export function Detected({ at }: { at: number | null }) {
  const { t } = useTranslation();
  return (
    <p>
      {t('detail.detected')} <Age at={at} />
    </p>
  );
}
