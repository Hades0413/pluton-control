/** The manual, in English. Same structure as `content.es.ts`; app labels come from its texts. */
import type { TFunction } from 'i18next';
import { PERMISSIONS } from '../accounts/permissions';
import { PRIORITY_GLYPHS, PRIORITY_TONES } from '../today/sections';
import type { Priority } from '../../bindings/Priority';
import type { GuideChrome, GuideSection, Sample } from './types';

const WHY_PERMISSION: Record<(typeof PERMISSIONS)[number], string> = {
  Metadata: 'The list of repositories and their basic data.',
  Actions: 'CI runs, their jobs and their logs.',
  Contents: 'Branches, commits and their diffs, a workflow file and the code around a secret.',
  'Pull requests': 'Open pull requests and whether they can be merged.',
  Deployments: 'Which version is published in each environment and whether it failed.',
  'Dependabot alerts': 'Known flaws in the libraries you use.',
  'Secret scanning alerts': 'Keys or passwords that were left written in the code.',
};

/** Lo que rodea al texto: buscador e índice. */
export const chrome: GuideChrome = {
  search: 'Search the guide',
  index: 'Guide sections',
  jump: 'Jump to a section',
  count: (n) => (n === 1 ? '1 section' : `${n} sections`),
  none: 'No section mentions that. Try another word.',
  reset: 'Show the whole guide',
  goTo: (name) => `Go to ${name}`,
};

export default function guide(t: TFunction): GuideSection[] {
  const priority = (key: Priority, text: string): Sample => ({
    glyph: PRIORITY_GLYPHS[key],
    tone: PRIORITY_TONES[key],
    label: t(`priority.${key}`, { count: 2 }),
    text,
  });
  return [
    {
      id: 'start',
      title: 'Getting started',
      blocks: [
        'Plutón Control answers one question: how are my repositories doing? A repository is the folder of a project on GitHub, with all its history.',
        'It reads by itself. On GitHub it changes something only when you ask for it and confirm: merging or responding to a pull request, creating one, and re-running or cancelling a run. What was sent is kept in “Settings”, under “Done on GitHub”.',
        { heading: 'Connecting an account' },
        {
          steps: [
            'On GitHub, create a classic token. The “Create the token on GitHub” button already ticks repo, workflow and read:org.',
            'Give it an expiry: it can write to everything you can. If your organization uses SSO, authorize it there.',
            `In Settings, press “${t('accounts.connect')}”, type the owner and paste the token.`,
            'Data comes in little by little, active repositories first. The first read takes a couple of minutes.',
          ],
        },
        'The same token works for your user and your organizations: after connecting the first one, the others are offered. If your installation offers it, you can use “Connect with GitHub” instead of tokens, but that way it only reads.',
        { heading: 'If you only want to look' },
        'Use one “fine-grained” token per user or organization, with these read-only permissions. It cannot act on GitHub.',
        { words: PERMISSIONS.map((name) => [name, WHY_PERMISSION[name]] as const) },
        'No Administration permission is needed. Without a permission, what depends on it shows as “No permission”, never as zero.',
        {
          go: 'settings',
          settings: 'accounts',
          label: `${t('nav.settings')}: ${t('accounts.title')}`,
        },
      ],
    },
    {
      id: 'today',
      title: t('nav.today'),
      blocks: [
        'Everything that needs your attention, from all your accounts, in one list. The most urgent comes first.',
        {
          samples: [
            priority(
              'leakedSecret',
              'A key was written in the code. Create another, put it where it is used and revoke the old one.',
            ),
            priority(
              'criticalAlert',
              'A library you use has a serious, known flaw. Updating it is usually enough.',
            ),
            priority(
              'brokenDefaultBranch',
              'The latest check of a workflow on the main branch failed, timed out or never started. Fix it before merging more changes.',
            ),
            priority(
              'failedDeployment',
              'The latest finished publication to an environment failed. Check its log and run it again.',
            ),
            priority(
              'highAlert',
              'Serious flaws in libraries. Not the first thing, but they pile up.',
            ),
            priority(
              'greenPullRequest',
              'Proposed changes that are not drafts and whose checks all passed. They are waiting for a review.',
            ),
            priority(
              'token',
              'A token GitHub rejects, awaiting approval or expiring within 14 days, and the dates you noted that are getting close.',
            ),
          ],
        },
        'Medium and low alerts are not listed here: see Repos.',
        { heading: 'Reading the screen' },
        {
          list: [
            'The counters at the top say how many notices there are of each kind. Press one to jump to its group.',
            `“${t('plan.title')}” suggests the order: a rejected token goes first, because nothing updates without it.`,
            'Press a notice and it opens beside the list (over it in a narrow window) with what to do.',
            `“${t('postpone.title')}” sets a notice aside for 1 day, 1 week or 1 month, or “${t('postpone.untilChange')}” (not for leaked secrets). Only on this computer: nothing changes on GitHub. It comes back when due or if it gets worse.`,
            `“${t('today.search')}” filters by repository, text or library, ignoring case and accents.`,
          ],
        },
        { heading: 'The tray icon' },
        {
          samples: [
            {
              tone: 'danger',
              label: t('tray.status.urgent'),
              text: 'Red: a leaked secret, a critical alert or broken CI on a main branch.',
            },
            {
              tone: 'warning',
              label: t('tray.status.attention'),
              text: 'Yellow: some other notice is pending, or the data is old.',
            },
            {
              tone: 'ok',
              label: t('tray.status.ok'),
              text: 'Green: nothing pending and recent data.',
            },
          ],
        },
        { go: 'today' },
      ],
    },
    {
      id: 'repos',
      title: t('nav.repos'),
      blocks: [
        'How each repository is doing, at a glance. Each row has a verdict, set by the worst thing happening to it.',
        {
          samples: [
            {
              tone: 'danger',
              label: t('verdict.level.critical'),
              text: 'It has an exposed key or a critical alert.',
            },
            {
              tone: 'danger',
              label: t('verdict.level.broken'),
              text: 'The check on its main branch is failing.',
            },
            { tone: 'warning', label: t('verdict.level.high'), text: 'It has high alerts.' },
            {
              tone: 'warning',
              label: t('verdict.level.unwatched'),
              text: 'Dependabot is off or GitHub does not offer it: library flaws will not show here even if they exist.',
            },
            {
              tone: 'neutral',
              label: t('verdict.level.unknown'),
              text: 'Something could not be read, for lack of permission or because it was not queried yet.',
            },
            { tone: 'neutral', label: t('verdict.level.low'), text: 'Only medium or low alerts.' },
            { tone: 'ok', label: t('verdict.level.ok'), text: 'Nothing to do.' },
          ],
        },
        `Quick filters count how many there are of each kind. “${t('views.saveCurrent')}” stores the current filters under a name.`,
        'Pressing a repository opens its card: what is happening, what is pending, its branches and its information (description, languages, licence, latest release, recent changes and who contributes). That information is requested from GitHub when you open it; whatever cannot be read is said so.',
        { heading: `${t('audit.views.audit')} and ${t('audit.views.cleanup')}` },
        `“${t('audit.views.audit')}” compares each repository with a fixed list of rules and says what is missing, why it matters and how to fix it. “${t('audit.outcome.unknown')}” and “${t('audit.outcome.notApplicable')}” do not count as failures.`,
        `“${t('audit.views.cleanup')}” suggests archiving repositories idle for 3, 6, 12 or 24 months. Archiving is done on GitHub.`,
        { go: 'repos' },
      ],
    },
    {
      id: 'git',
      title: t('nav.git'),
      blocks: [
        'Here you work with the project folders on this computer: see what you changed, save it, move between branches and push or pull, without typing commands.',
        `To start, press “${t('git.repo.find')}” and pick the folder where you keep your projects, or “${t('git.repo.clone')}” to download one.`,
        { heading: 'Day to day' },
        {
          steps: [
            `Get what is new with “${t('git.bar.pull')}” before you start.`,
            `Work on your files. They show up under “${t('git.changes.unstaged')}”.`,
            `Press “${t('git.changes.stage')}” on the ones you want to save; in the differences you can stage a single block.`,
            'Write what you changed and press the save button (or Ctrl + Enter). That is a commit.',
            `Send it with “${t('git.bar.push')}”.`,
          ],
        },
        { heading: 'Reorder, compare and recover' },
        {
          list: [
            `“${t('git.bar.undo')}” and “${t('git.bar.redo')}” say what they will undo (a commit, a merge, a branch switch…). If it is already pushed, you are asked first.`,
            'Drag one branch onto another, or use its “⋯” menu, to merge, squash or rebase. You see first how many commits come in and which files would conflict.',
            `The eye on each branch hides it from history; “${t('git.refs.solo')}” keeps only that one. “${t('git.history.showAll')}” brings them back.`,
            'Right click on a commit to reorder commits from there (interactive rebase), compare it, copy it, revert it or go back to it. Ctrl and click marks several to copy them to your branch.',
            `On the files of a commit, “${t('git.detail.restore')}” brings that version back.`,
            `Under “${t('git.bar.more')}”, “${t('git.bar.lost')}” finds what was left without a branch.`,
            `To find out when some code came in or went out, type it in the history search and press the button that shows below. With a right click, “${t('git.detail.patch')}” takes a commit to a file; “${t('git.bar.applyPatch')}” brings it in, not committed yet.`,
          ],
        },
        { heading: 'Groups and branch cleanup' },
        {
          list: [
            `In “${t('git.repo.all')}”, the repositories of one project show together (back, front, mobile…). It is worked out from the name and the folder; if it gets it wrong, use “${t('git.group.move')}” in the “⋯” menu or drag the row. Nothing moves on disk.`,
            `With one open, the others of its group show at the top so you can jump between them (Alt + 1 to 9). “${t('git.group.fetch')}” checks all of them for news, one by one.`,
            `“${t('git.group.update')}” fetches all of them and moves forward the ones with nothing of yours in the way; it says why it leaves the rest.`,
            `“${t('git.prune.open')}” shows under the branches when one is already merged or was deleted on the remote. You choose which; “${t('git.bar.undo')}” brings them back one by one while the app stays open.`,
          ],
        },
        { heading: 'Shortcuts for daily work' },
        {
          list: [
            `“${t('git.openIn.button')}” opens the repository or a file in your editor or terminal (Ctrl + Shift + A and Ctrl + Ñ or Ctrl + \`).`,
            `The arrow next to the save button keeps “${t('git.commit.modePush')}” on. Under the message you can add “${t('git.coauthors.button')}”.`,
            `“${t('git.bar.pr')}” shows what your branch would bring to the main one and whether it would conflict, and opens GitHub to confirm.`,
            `“${t('git.history.near')}” leaves only your branch and the main one in history. Mark a continuous stretch of commits to view them together.`,
            `“${t('git.repo.create')}” creates an empty project from scratch.`,
          ],
        },
        { heading: 'When something goes wrong' },
        {
          list: [
            `Discarding changes first keeps a copy under “${t('git.refs.stashes')}”.`,
            `“${t('git.bar.undoCommit')}” (under “${t('git.bar.more')}”) removes the last commit and keeps its changes staged.`,
            'If two people changed the same thing, a notice shows at the top: choose what to keep in each file, or cancel and everything goes back to how it was.',
            'Anything that could lose work asks for confirmation first.',
          ],
        },
        'History is not asked from GitHub: the “to push” and “to pull” numbers are from your last fetch.',
        { heading: 'Security review' },
        {
          list: [
            `“${t('git.bar.review')}” looks, on this computer and without the network, for keys and sensitive files in what you are about to push, and risky GitHub Actions workflows. Pushing a branch or a tag checks the same: if there is a key, or something could not be checked, the push stops before anything is sent and you decide.`,
            `Dependencies are only checked when you ask (or tick “${t('git.review.dependencies.always')}”): the names and versions of your public packages are sent to GitHub, without your account.`,
            `What it does not check: commit messages and submodules. In Python and .NET an advisory may be missing, because GitHub stores the same package under several names. It does not analyse the logic of your code, and it does not replace Dependabot or an audit. Finding nothing does not guarantee there is nothing.`,
          ],
        },
        { go: 'git' },
      ],
    },
    {
      id: 'ci',
      title: t('nav.ci'),
      blocks: [
        'CI is the automatic checks run on every change: build, test, review. Each series is a workflow, and each time it is launched is a run.',
        { heading: t('ci.views.runs') },
        {
          samples: [
            {
              tone: 'running',
              label: t('ci.running'),
              text: 'What is running or waiting its turn. It updates by itself.',
            },
            {
              tone: 'danger',
              label: t('ci.failing'),
              text: 'Your workflows whose latest run failed. Open one to see the failing job and step.',
            },
            {
              tone: 'warning',
              label: t('ci.updates'),
              text: 'Library update attempts that did not work. The library stays as it was.',
            },
            { tone: 'ok', label: t('ci.rest'), text: 'Workflows that are fine.' },
            {
              tone: 'warning',
              label: t('ci.longRunning'),
              text: 'It has been going too long: it may be stuck.',
            },
          ],
        },
        'A run queued or waiting for approval for 15 minutes or more is flagged: there may be no machine free for it, or someone has to approve it on GitHub.',
        'Opening a run shows its jobs, the notes on what failed, the workflow file and the step log. “' +
          t('ci.history.title') +
          '” compares it with earlier ones.',
        { heading: t('ci.views.branches') },
        'The graph draws a repository’s history: the main branch and the ones that leave it, with their commits, versions and the CI state of each. In the branch panel, press one to highlight it. If a branch’s CI started failing, a sentence at the top says so and takes you to that commit. You can search a commit by message, author or code, and open it to see which files it touched and their diffs. Diffs of files that usually hold keys are not shown.',
        { heading: t('ci.views.deployments') },
        'Which version is published in each environment (production, for instance) and whether the last publication worked.',
        { go: 'ci' },
      ],
    },
    {
      id: 'pulls',
      title: t('nav.pulls'),
      blocks: [
        'A pull request (PR) is a proposed change waiting for someone to review it and merge it into the code. Here are all the open ones, from all your repositories, grouped by what needs doing.',
        {
          samples: (
            [
              [
                'ready',
                'ok',
                'Checks pass and it is not a draft. GitHub may still require a review.',
              ],
              ['failing', 'danger', 'Some check failed: fix it before merging.'],
              ['running', 'running', 'Checks have not finished.'],
              ['draft', 'neutral', 'Whoever opened it is still preparing it.'],
              ['noCi', 'neutral', 'No check with a result is known.'],
            ] as const
          ).map(([group, tone, text]) => ({ tone, label: t(`pulls.group.${group}`), text })),
        },
        `You can see all, only “${t('pulls.people')}” or only “${t('pulls.bots')}” (opened by a program such as Dependabot), pick a repository or search by title, number, author or repository. Automatic ones updating the same library are grouped and say in how many repositories they are.`,
        'Passing checks do not mean it can be merged; opening the PR shows what GitHub says (conflicts, whether branch protection blocks it, whether it is behind the main branch) and the files it changes, with their diffs.',
        { heading: 'Merging and responding' },
        {
          words: [
            [
              t('remote.merge.open'),
              'Only possible if GitHub sees nothing in the way. You choose how, and exactly the commit you saw goes in: if the branch changes first, nothing is done.',
            ],
            [
              t('remote.answer.open'),
              'Approve, request changes or comment. You cannot approve your own.',
            ],
            [
              t('remote.close.open'),
              'Closed without merging. The branch stays and it can be reopened.',
            ],
          ],
        },
        'Each action is sent only once. If GitHub does not answer, you are told it is not known whether it was done: check there before repeating it.',
        { go: 'pulls' },
      ],
    },
    {
      id: 'calendar',
      title: t('nav.calendar'),
      blocks: [
        'Dates on which something stops working: connected tokens and whatever you note down (domains, certificates, keys).',
        {
          samples: [
            {
              tone: 'danger',
              label: t('calendar.group.expired'),
              text: 'The date has passed. Renew it and update the date.',
            },
            {
              tone: 'warning',
              label: t('calendar.group.soon'),
              text: 'Not long left: within the notice days you set (14 if you set none).',
            },
            { tone: 'neutral', label: t('calendar.group.later'), text: 'There is still time.' },
          ],
        },
        'Note the date, never the key: the app rejects text that looks like one, but cannot recognise them all.',
        `With “${t('calendar.export.button')}” you take a copy to your own calendar.`,
        { go: 'calendar' },
      ],
    },
    {
      id: 'trends',
      title: t('nav.trends'),
      blocks: [
        'How things change over the days: alerts by severity, open PRs and repositories with a red main branch, adding up all visible owners.',
        {
          list: [
            'One snapshot a day, numbers only and only on this computer, with the app open and data from the last 24 hours. Kept for 400 days.',
            'A day without a snapshot shows as a gap, not as zero.',
            'If exclusions, hidden owners or accounts change, that day is marked: do not compare across the mark.',
            'On every chart, fewer alerts or broken branches is good news.',
          ],
        },
        { go: 'trends' },
      ],
    },
    {
      id: 'assistant',
      title: t('nav.assistant'),
      blocks: [
        'Optional and off by default. It explains an alert, a PR or a CI failure in plain words and answers questions about your repositories. It uses your key with the provider you choose, which may charge you.',
        'It only answers: it changes nothing and opens no links. It can be wrong: check before acting.',
        'Nothing is sent by itself. The first time something goes to a destination, you must first see exactly what will leave.',
        { go: 'assistant' },
        {
          go: 'settings',
          settings: 'assistant',
          label: `${t('nav.settings')}: ${t('assistant.title')}`,
        },
      ],
    },
    {
      id: 'pc',
      title: t('nav.pc'),
      blocks: [
        'Optional and off by default. It shows local disks, memory, uptime, whether a restart is needed and Ubuntu’s update notice.',
        'It only reads while you look at the screen, without administrator rights and without running programs. It does not go to the assistant or the weekly note.',
        { go: 'pc' },
        { go: 'settings', settings: 'mypc', label: `${t('nav.settings')}: ${t('pc.title')}` },
      ],
    },
    {
      id: 'settings',
      title: t('nav.settings'),
      blocks: [
        {
          words: [
            [
              t('accounts.title'),
              'Connect, hide or disconnect accounts. Hiding an owner stops showing and querying it, but keeps its token.',
            ],
            [
              t('rules.title'),
              'Tag as “work” or “client”, or exclude. Excluding deletes what was stored and stops asking GitHub for it.',
            ],
            [
              t('noticeSettings.title'),
              'What the desktop tells you about and when it stays quiet.',
            ],
            [t('note.title'), 'A weekly summary in a file in the folder you choose.'],
            [t('preferences.title'), 'Theme, language, density, text size and fonts.'],
            [t('menu.title'), 'Which sections are shown, in what order and which one opens first.'],
            [t('startup.title'), 'Start when you sign in and stay in the tray.'],
            [t('sync.title'), 'When each source last answered well and what to do if it fails.'],
            [
              t('update.title'),
              'Look for a new version. Nothing is downloaded or installed unless you ask.',
            ],
          ],
        },
        { go: 'settings' },
      ],
    },
    {
      id: 'how',
      title: 'How it works',
      blocks: [
        'The app asks GitHub, stores what it reads on this computer and the screens show what is stored. The detail of a run, a commit, the branches or a repository card is requested when you open it.',
        { heading: 'How often it asks' },
        'It depends on whether the window is visible or in the tray, and on whether the repository is moving (it had activity in the last 7 days).',
        {
          words: [
            ['CI running', 'Every 10 seconds when visible; every 2 minutes in the tray.'],
            ['CI of an active repository', 'Every 2 minutes when visible; every 5 in the tray.'],
            [
              'Alerts, PRs and deployments of an active repository',
              'Every 5 minutes when visible; every 15 in the tray.',
            ],
            [
              'An idle repository',
              'CI every 15 minutes (30 in the tray). Everything else, hourly.',
            ],
            ['Accounts and repository list', 'Every 5 minutes when visible; every 15 in the tray.'],
          ],
        },
        `“${t('sync.now')}” asks for everything now, in batches. It is ignored if you pressed it less than 30 seconds ago.`,
        'With the app closed nothing is queried. If you close the window and there is a system tray, it stays in the tray.',
        { heading: 'When something is missing' },
        `If part could not be read, the bar at the top says what is missing, whose it is and how old what you see is. A passing failure is retried by itself, within 5 minutes at most. If you need to act (a token or a permission), it says so. “${t('state.retry')}” asks again now.`,
        'If GitHub asks to wait because there are too many requests, that account pauses for a while, 1 to 15 minutes.',
        `Data counts as old (“${t('data.state.stale')}”) when the oldest part is more than 75 minutes old.`,
        { heading: 'Why a notification may be late' },
        {
          list: [
            'Only what is new is notified, grouped.',
            'No notifications while the window is in front.',
            'In the tray it asks less often, as in the table above.',
            'During quiet hours nothing sounds; when they end you get at most one summary.',
            'The app must be running, even if only in the tray.',
          ],
        },
        {
          go: 'settings',
          settings: 'notices',
          label: `${t('nav.settings')}: ${t('noticeSettings.title')}`,
        },
      ],
    },
    {
      id: 'privacy',
      title: 'Privacy and security',
      blocks: [
        {
          list: [
            'Read only: the GitHub API is only asked for data. “Connect with GitHub”, if you use it, also sends the two sign-in requests.',
            'The token and the assistant key are stored only in the system keyring.',
            'What is read (including private repository names) stays in a cache on this computer, readable only by your user.',
            'No telemetry. At most once a day it may check for a new version, without a token (GitHub sees your IP address); it can be turned off.',
          ],
        },
        { heading: 'What is masked, and its limits' },
        'The code around a secret, a workflow file and the diffs of a commit go through rules that mask what looks like a key before being shown. Diffs of files that usually hold keys are not shown.',
        'A step log is shown as GitHub delivers it. If you include it in a question to the assistant, it is masked before being sent.',
        'The rules do not catch everything: a short password with no telling name could be visible. If something was exposed, revoke it, masked or not.',
        { heading: 'What the assistant receives, and when' },
        {
          list: [
            'Only when you ask, and only the provider you choose.',
            'Your question and data about the matter: titles, descriptions, repository and file names.',
            'Never secret values, tokens, file contents or email addresses.',
            'Private, work or client repositories only if you include them one by one. Excluded ones and hidden owners, never.',
            'The log of a failed step, only if you include it.',
          ],
        },
      ],
    },
    {
      id: 'keys',
      title: 'Keyboard shortcuts',
      blocks: [
        {
          keys: [
            [
              ['Ctrl', 'K'],
              'Open the palette: go to a screen or a repository, refresh, change owner or theme.',
            ],
            [['Ctrl', '1…9'], 'Go to a screen of the menu, by its position.'],
            [['Ctrl', 'F'], `On ${t('nav.today')}, jump to the notice filter.`],
            [
              ['↑', '↓'],
              'With a detail open and focus on it or on the list: previous or next one.',
            ],
            [['Esc'], 'Close the detail, a dialog or a help text.'],
            [['Ctrl', 'Enter'], `On ${t('nav.git')}, save the commit you are writing.`],
            [['Ctrl', 'Z'], `On ${t('nav.git')}, undo the last thing; with Shift, redo it.`],
            [['?'], `On ${t('nav.git')}, see all its shortcuts.`],
            [['Tab'], 'Move between controls. “' + t('nav.skip') + '” is the first one.'],
          ],
        },
        'In the branch graph: arrows move through commits, Enter opens one and “/” goes to the search box. Inside it, Enter goes to the next result and Shift + Enter to the previous one.',
        'In Local Git: arrows, Home, End and page keys move through history; the menu key or right click opens a row’s actions, and Esc closes the open file.',
      ],
    },
    {
      id: 'words',
      title: 'Words',
      blocks: [
        {
          words: [
            ['Repository', 'The folder of a project on GitHub, with its history.'],
            ['Owner', 'The user or organization a repository belongs to.'],
            ['Commit', 'One save in the project history, with its author and message.'],
            [
              'Branch',
              'A separate line of work. The main one is the good one; others leave it and come back.',
            ],
            ['Pull request (PR)', 'A proposed change waiting for someone to review it.'],
            ['Merge', 'Bring the changes of one branch into another, usually the main one.'],
            ['CI', 'The automatic checks run on every change.'],
            [
              'Workflow and run',
              'A workflow is a series of checks; a run is each time it is launched.',
            ],
            ['Job and step', 'The parts of a run: a job has several steps.'],
            ['Runner', 'The machine that runs the checks: GitHub’s or yours.'],
            [
              'Dependabot',
              'The GitHub service that reports flaws in the libraries you use and proposes updates.',
            ],
            [
              'Alert and severity',
              'A known security flaw; critical, high, medium or low by the damage it can do.',
            ],
            [
              'Leaked secret',
              'A key or password left written in the repository. Deleting it is not enough: it stays in the history.',
            ],
            [
              'Deployment and environment',
              'Publishing a version somewhere it is used, such as production.',
            ],
            ['Tag (version)', 'A name put on a commit to mark a version, such as v1.2.0.'],
            [
              'Token',
              'A limited password you create on GitHub so the app can read without using yours.',
            ],
            ['Stage', 'Choose which changes go into the next commit.'],
            ['Fetch', 'See what is new on the remote without touching your files.'],
            ['Pull and push', 'Bring the remote commits into your branch, or send yours.'],
            ['Stash', 'Set changes aside without committing, to get them back later.'],
            ['Rebase', 'Replay your commits on top of another branch, one by one.'],
            ['Conflict', 'Two changes to the same lines that git cannot join on its own.'],
            ['Archive', 'Leave a repository read-only.'],
          ],
        },
      ],
    },
    {
      id: 'trouble',
      title: 'If something fails',
      blocks: [
        {
          words: [
            [
              t('data.state.offline'),
              'GitHub cannot be reached. You see the last data; it retries by itself. Check the network.',
            ],
            [
              'No permission',
              'The token lacks that permission. Add it on GitHub, read-only, and refresh.',
            ],
            [
              'Token rejected or expired',
              'Create a new read-only one and connect the account again in Settings.',
            ],
            [
              t('token.pendingApproval'),
              'An organization administrator has to approve it. Meanwhile only public data is shown.',
            ],
            [
              t('data.state.stale'),
              'The app was not open or something could not be read. Press “' + t('sync.now') + '”.',
            ],
            ['Keyring locked', 'Unlock the system keyring and press “' + t('state.retry') + '”.'],
            [
              'No data is shown',
              'There is an error in labels.toml. This is on purpose, so an exclusion is never skipped: the app names the line.',
            ],
            [
              'No tray icon',
              'The AppIndicator extension is needed (Ubuntu ships it). Without it, closing the window quits the app.',
            ],
            [
              'An owner is missing',
              'It may be hidden or excluded, or renamed on GitHub: connect it again.',
            ],
          ],
        },
        { go: 'settings', settings: 'sync', label: `${t('nav.settings')}: ${t('sync.title')}` },
      ],
    },
  ];
}
