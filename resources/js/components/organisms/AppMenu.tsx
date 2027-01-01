import { usePage } from '@inertiajs/react';
import { useState } from 'react';
import { useRequest } from '../../hooks/useRequest';
import { chooseTheme, currentTheme, type Theme } from '../../theme';
import type { AppProps } from '../../types';
import Button from '../atoms/Button';
import Menu from '../molecules/Menu';

const RELEASES = 'https://github.com/TimeZHero/watcher/releases';

interface Props {
    isUpdating: boolean;
    onUpdate: () => void;
}

function ThemeSwitch() {
    const [theme, setTheme] = useState(currentTheme);
    const other: Theme = theme === 'dark' ? 'light' : 'dark';

    function toggle() {
        chooseTheme(other);
        setTheme(other);
    }

    return (
        <Button variant="ghost" icon={theme === 'dark' ? 'sun' : 'moon'} onClick={toggle}>
            {other === 'dark' ? 'Dark mode' : 'Light mode'}
        </Button>
    );
}

/** What concerns the app itself rather than the feeds: its look, its version and its updates. */
export default function AppMenu({ isUpdating, onUpdate }: Props) {
    const { name, version, update } = usePage<AppProps>().props;
    const check = useRequest('post', '/update-checks', { only: ['update'] });

    return (
        <Menu label={`${name} menu`}>
            {() => (
                <>
                    <ThemeSwitch />
                    <div className="menu-group">
                        <span className="menu-title">
                            {name} {version}
                        </span>
                        {update === null ? (
                            <Button variant="ghost" icon="refresh" busy={check.busy} onClick={() => check.send()}>
                                Check for updates
                            </Button>
                        ) : (
                            <>
                                <Button variant="mark" icon="download" busy={isUpdating} onClick={onUpdate}>
                                    {isUpdating ? `Updating to ${update}…` : `Update to ${update}`}
                                </Button>
                                <Button
                                    variant="ghost"
                                    icon="external"
                                    href={`${RELEASES}/tag/v${update}`}
                                    target="site"
                                >
                                    What’s new
                                </Button>
                            </>
                        )}
                    </div>
                </>
            )}
        </Menu>
    );
}
