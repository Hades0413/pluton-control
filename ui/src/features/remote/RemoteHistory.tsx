/** El registro de lo hecho en GitHub desde aquí. Está solo en este equipo y no guarda los textos. */
import { useTranslation } from 'react-i18next';
import type { RemoteOutcome } from '../../bindings/RemoteOutcome';
import { Age } from '../../components/Age';
import { Badge, type Tone } from '../../components/Badge';
import { List } from '../../components/List';
import { QueryView } from '../../components/QueryView';
import { RepoName } from '../../components/RepoName';
import { Row } from '../../components/Row';
import { Empty } from '../../components/States';
import { useRemoteHistory } from './remote';

const TONES: Record<RemoteOutcome, Tone> = {
  done: 'ok',
  refused: 'neutral',
  notSent: 'neutral',
  uncertain: 'warning',
};

export function RemoteHistory() {
  const { t } = useTranslation();
  const history = useRemoteHistory();
  return (
    <QueryView query={history}>
      {(entries) =>
        entries.length === 0 ? (
          <Empty>{t('remote.history.empty')}</Empty>
        ) : (
          <List
            id="remoteHistory"
            label={t('remote.history.title')}
            items={entries}
            itemKey={(entry) => entry.id}
          >
            {(entry) => (
              <Row
                aside={
                  <>
                    <Badge tone={TONES[entry.outcome]}>
                      {t(`remote.outcome.${entry.outcome}`)}
                    </Badge>
                    <Age at={entry.at} />
                  </>
                }
              >
                <strong>{t(`remote.kind.${entry.kind}`)}</strong>{' '}
                <RepoName owner={entry.owner} name={entry.repo} />
                {entry.target !== null &&
                  entry.kind !== 'rerun' &&
                  entry.kind !== 'cancel' &&
                  ` #${entry.target}`}
              </Row>
            )}
          </List>
        )
      }
    </QueryView>
  );
}
