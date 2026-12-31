/** Bajo el mensaje: la plantilla del repositorio y con quién se ha hecho el cambio. */
import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { GitPerson } from '../../../bindings/GitPerson';
import { Button } from '../../../components/Button';
import { Checkbox } from '../../../components/Checkbox';
import { SearchField } from '../../../components/SearchField';
import { Loading } from '../../../components/States';
import { fold } from '../../../format/text';
import { errorCode, useTransport } from '../../../transport/transport';
import { GitError } from '../Problem';
import styles from './CommitExtras.module.css';

export function CommitExtras({
  id,
  wanted,
  empty,
  chosen,
  onChosen,
  onTemplate,
}: {
  id: string;
  /** Ya se está escribiendo el mensaje. */
  wanted: boolean;
  empty: boolean;
  chosen: readonly GitPerson[];
  onChosen: (people: readonly GitPerson[]) => void;
  onTemplate: (text: string) => void;
}) {
  const { t } = useTranslation();
  const transport = useTransport();
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState('');
  const query = useQuery({
    queryKey: ['git', 'commitHelp', id],
    queryFn: () => transport.commitHelp(id),
    enabled: wanted || open,
    staleTime: 60_000,
  });
  const template = query.data?.template;
  const found = (query.data?.people ?? []).filter((person) =>
    fold(person.name).includes(fold(search.trim())),
  );
  const has = (person: GitPerson) => chosen.some((each) => each.id === person.id);
  return (
    <>
      <Button aria-expanded={open} title={t('git.coauthors.why')} onClick={() => setOpen(!open)}>
        {t('git.coauthors.button')}
      </Button>
      {template && empty && (
        <Button onClick={() => onTemplate(template)}>{t('git.commit.template')}</Button>
      )}
      {chosen.length > 0 && (
        <ul className={styles['chips']} aria-label={t('git.coauthors.chosen')}>
          {chosen.map((person) => (
            <li key={person.id}>
              <span>{person.name}</span>
              <button
                type="button"
                aria-label={t('git.coauthors.remove', { name: person.name })}
                onClick={() => onChosen(chosen.filter((each) => each.id !== person.id))}
              >
                ×
              </button>
            </li>
          ))}
        </ul>
      )}
      {open && (
        <div
          className={styles['panel']}
          role="group"
          aria-label={t('git.coauthors.button')}
          onKeyDown={(event) => {
            if (event.key === 'Escape') {
              event.stopPropagation();
              setOpen(false);
            }
          }}
        >
          <p className={styles['muted']}>{t('git.coauthors.why')}</p>
          <SearchField
            hideLabel
            label={t('git.coauthors.search')}
            value={search}
            onChange={setSearch}
          />
          {query.isPending && <Loading />}
          {query.isError && <GitError code={errorCode(query.error)} />}
          {query.data && found.length === 0 && (
            <p className={styles['muted']} role="status">
              {t('git.coauthors.none')}
            </p>
          )}
          <ul className={styles['people']}>
            {found.map((person) => (
              <li key={person.id}>
                <Checkbox
                  label={person.name}
                  checked={has(person)}
                  onChange={(on) =>
                    onChosen(
                      on ? [...chosen, person] : chosen.filter((each) => each.id !== person.id),
                    )
                  }
                />
              </li>
            ))}
          </ul>
        </div>
      )}
    </>
  );
}
