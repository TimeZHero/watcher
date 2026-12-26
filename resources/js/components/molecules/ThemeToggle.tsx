import { useState } from 'react';
import { chooseTheme, currentTheme, type Theme } from '../../theme';
import Button from '../atoms/Button';

export default function ThemeToggle() {
    const [theme, setTheme] = useState(currentTheme);
    const other: Theme = theme === 'dark' ? 'light' : 'dark';

    function toggle() {
        chooseTheme(other);
        setTheme(other);
    }

    return (
        <Button
            variant="ghost"
            icon={theme === 'dark' ? 'sun' : 'moon'}
            label={`Switch to ${other} mode`}
            onClick={toggle}
        />
    );
}
