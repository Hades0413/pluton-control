/** El manual de la aplicación. Cada idioma va en su propio trozo y solo se carga el que se usa. */
import { useEffect } from 'react';
import { ready } from '../../app/ready';
import { useTranslation } from 'react-i18next';
import { href } from '../../app/router';
import { useSession, useSessionState } from '../../app/session';
import { Badge } from '../../components/Badge';
import { Button } from '../../components/Button';
import { Glyph } from '../../components/Icon';
import { SearchField } from '../../components/SearchField';
import { Select } from '../../components/Select';
import { Empty } from '../../components/States';
import { fold } from '../../format/text';
import { openSettings } from '../assistant/jump';
import styles from './Guide.module.css';
import { GUIDE_KEY } from './open';
import type { Block, GuideContent, GuideId, GuideSection, Sample } from './types';

const manual = (load: () => Promise<GuideContent>) =>
  ready(async () => {
    const content = await load();
    return () => <Manual content={content} />;
  });
const Spanish = manual(() => import('./content.es'));
const English = manual(() => import('./content.en'));

/** Todo el texto de un apartado, para buscar en él. */
function textOf(block: Block): string {
  if (typeof block === 'string') {
    return block;
  }
  if ('heading' in block) {
    return block.heading;
  }
  if ('list' in block) {
    return block.list.join(' ');
  }
  if ('steps' in block) {
    return block.steps.join(' ');
  }
  if ('samples' in block) {
    return block.samples.map(({ label, text }) => `${label} ${text}`).join(' ');
  }
  if ('words' in block) {
    return block.words.flat().join(' ');
  }
  if ('keys' in block) {
    return block.keys.map(([keys, text]) => `${keys.join(' ')} ${text}`).join(' ');
  }
  return block.label ?? '';
}

/** Lleva la vista y el foco al título de un apartado. */
function reveal(id: string) {
  const heading = document.getElementById(`guide-${id}`);
  heading?.focus({ preventScroll: true });
  heading?.scrollIntoView?.({ block: 'start' });
}

function Term({ sample: { label, glyph, tone } }: { sample: Sample }) {
  if (glyph) {
    return (
      <span className={`${styles['mark']} ${tone ? styles[tone] : ''}`}>
        <Glyph name={glyph} />
        {label}
      </span>
    );
  }
  return <Badge tone={tone ?? 'neutral'}>{label}</Badge>;
}

function Part({ block, goTo }: { block: Block; goTo: (name: string) => string }) {
  const { t } = useTranslation();
  const session = useSession();
  if (typeof block === 'string') {
    return <p>{block}</p>;
  }
  if ('heading' in block) {
    return <h3>{block.heading}</h3>;
  }
  if ('list' in block) {
    return (
      <ul>
        {block.list.map((each) => (
          <li key={each}>{each}</li>
        ))}
      </ul>
    );
  }
  if ('steps' in block) {
    return (
      <ol>
        {block.steps.map((each) => (
          <li key={each}>{each}</li>
        ))}
      </ol>
    );
  }
  if ('samples' in block) {
    return (
      <dl className={styles['pairs']}>
        {block.samples.map((sample) => (
          <div key={sample.label}>
            <dt>
              <Term sample={sample} />
            </dt>
            <dd>{sample.text}</dd>
          </div>
        ))}
      </dl>
    );
  }
  if ('words' in block) {
    return (
      <dl className={styles['pairs']}>
        {block.words.map(([word, meaning]) => (
          <div key={word}>
            <dt>{word}</dt>
            <dd>{meaning}</dd>
          </div>
        ))}
      </dl>
    );
  }
  if ('keys' in block) {
    return (
      <dl className={styles['pairs']}>
        {block.keys.map(([keys, meaning]) => (
          <div key={keys.join()}>
            <dt className={styles['keys']}>
              {keys.map((key) => (
                <kbd key={key}>{key}</kbd>
              ))}
            </dt>
            <dd>{meaning}</dd>
          </div>
        ))}
      </dl>
    );
  }
  const { go, settings, label } = block;
  return (
    <a
      className={styles['go']}
      href={href(go)}
      onClick={
        settings
          ? (event) => {
              event.preventDefault();
              openSettings(session, settings);
            }
          : undefined
      }
    >
      {goTo(label ?? t(`nav.${go}`))}
    </a>
  );
}

function Manual({ content: { chrome, default: guide } }: { content: GuideContent }) {
  const { t } = useTranslation();
  const session = useSession();
  const [query, setQuery] = useSessionState('guide.query', '');
  const [current, setCurrent] = useSessionState<string>(GUIDE_KEY, '');
  const sections = guide(t);
  const words = fold(query).split(/\s+/).filter(Boolean);
  const shown = sections.filter((section: GuideSection) => {
    const text = fold(`${section.title} ${section.blocks.map(textOf).join(' ')}`);
    return words.every((word) => text.includes(word));
  });

  useEffect(() => {
    // Después de que la ventana haya puesto el foco en el título de la página.
    const frame = requestAnimationFrame(() => {
      const wanted = session.get(GUIDE_KEY);
      if (typeof wanted === 'string' && wanted !== '') {
        reveal(wanted);
      }
    });
    return () => cancelAnimationFrame(frame);
  }, [session]);

  const jump = (id: GuideId) => {
    setCurrent(id);
    reveal(id);
  };

  return (
    <div className={styles['page']}>
      <div className={styles['find']} role="search">
        <SearchField label={chrome.search} value={query} onChange={setQuery} />
        <p role="status">{words.length > 0 ? chrome.count(shown.length) : ''}</p>
      </div>
      {shown.length === 0 ? (
        <Empty action={<Button onClick={() => setQuery('')}>{chrome.reset}</Button>}>
          {chrome.none}
        </Empty>
      ) : (
        <div className={styles['layout']}>
          <nav className={styles['index']} aria-label={chrome.index}>
            <ul>
              {shown.map(({ id, title }) => (
                <li key={id}>
                  <button
                    type="button"
                    aria-current={id === current ? 'true' : undefined}
                    onClick={() => jump(id)}
                  >
                    {title}
                  </button>
                </li>
              ))}
            </ul>
          </nav>
          <div className={styles['jump']}>
            <Select
              label={chrome.jump}
              value={shown.some(({ id }) => id === current) ? current : (shown[0]?.id ?? '')}
              options={shown.map(({ id, title }) => [id as string, title] as const)}
              onChange={(id) => jump(id as GuideId)}
            />
          </div>
          <div className={styles['sections']}>
            {shown.map(({ id, title, blocks }) => (
              <section key={id} aria-labelledby={`guide-${id}`}>
                <h2 id={`guide-${id}`} tabIndex={-1}>
                  {title}
                </h2>
                {blocks.map((block, index) => (
                  <Part key={index} block={block} goTo={chrome.goTo} />
                ))}
              </section>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

export function GuidePage() {
  const { i18n } = useTranslation();
  return i18n.language === 'en' ? <English /> : <Spanish />;
}
