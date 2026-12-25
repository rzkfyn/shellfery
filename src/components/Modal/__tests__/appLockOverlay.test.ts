import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const mockAuthenticate = vi.fn().mockResolvedValue(true);
const mockCheckAvailability = vi.fn();

vi.mock('../../../stores/biometricStore', () => ({
  useBiometricStore: () => ({
    isAvailable: true,
    isEnabled: true,
    checkAvailability: mockCheckAvailability,
    authenticate: mockAuthenticate,
  }),
}));

vi.mock('../../../services/tauri', () => ({
  tauriApi: {
    totpValidateLogin: vi.fn().mockResolvedValue(true),
  },
}));

// Mock react hooks to execute effects synchronously for testing
vi.mock('react', async () => {
  const actual = await vi.importActual<typeof import('react')>('react');
  return {
    ...actual,
    useState: (initial: any) => [typeof initial === 'function' ? initial() : initial, vi.fn()],
    useEffect: (fn: () => any) => {
      fn();
    },
  };
});

import { AppLockOverlay } from '../AppLockOverlay';
import { resolveStartupLockState } from '../../../App';

describe('AppLockOverlay Auto-Lock Behavior', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('does NOT auto-invoke biometric authenticate when lock overlay opens', () => {
    AppLockOverlay({ isOpen: true, onUnlock: vi.fn() });

    // Advance any timers
    vi.runAllTimers();

    expect(mockCheckAvailability).toHaveBeenCalled();
    expect(mockAuthenticate).not.toHaveBeenCalled();
  });

  it('does not check availability when closed', () => {
    const element = AppLockOverlay({ isOpen: false, onUnlock: vi.fn() });

    expect(element).toBeNull();
    expect(mockCheckAvailability).not.toHaveBeenCalled();
    expect(mockAuthenticate).not.toHaveBeenCalled();
  });

  it('provides manual biometric unlock handler that invokes authenticate', async () => {
    const onUnlock = vi.fn();
    const element = AppLockOverlay({ isOpen: true, onUnlock }) as any;

    expect(element).not.toBeNull();
    // Locate the manual unlock button in rendered JSX tree inside <Dialog>
    const button = element.props.children[2].props.children[0];
    expect(button.props.type).toBe('button');

    await button.props.onClick();

    expect(mockAuthenticate).toHaveBeenCalledWith('Unlock ShellFerry');
    expect(onUnlock).toHaveBeenCalled();
  });

  it('shows initialError in an alert box while keeping manual biometric unlock available', () => {
    const element = AppLockOverlay({
      isOpen: true,
      onUnlock: vi.fn(),
      initialError: 'Failed to read totp.json: permission denied',
    }) as any;

    const form = element.props.children[3];
    const alertBox = form.props.children[2];
    expect(alertBox.props.role).toBe('alert');
    expect(alertBox.props.children[1].props.children).toBe(
      'Failed to read totp.json: permission denied'
    );

    const bioButton = element.props.children[2].props.children[0];
    expect(bioButton.props.type).toBe('button');
  });

  it('hides the code form and offers biometric-only unlock when totp is disabled and hasBackupCodes is false', () => {
    const element = AppLockOverlay({
      isOpen: true,
      onUnlock: vi.fn(),
      totpEnabled: false,
      hasBackupCodes: false,
    }) as any;

    const description = element.props.children[1].props.children[1].props.children;
    expect(description).toContain('No authenticator app or recovery codes are configured');

    const bioButton = element.props.children[2].props.children[0];
    expect(bioButton.props.type).toBe('button');

    // Divider ("Or enter code") is omitted in biometric-only mode
    expect(element.props.children[2].props.children[1]).toBe(false);

    // Code form is not rendered in biometric-only mode
    expect(element.props.children[3]).toBeNull();
  });

  it('keeps the code form when security config failed to load (initialError present)', () => {
    const element = AppLockOverlay({
      isOpen: true,
      onUnlock: vi.fn(),
      totpEnabled: false,
      hasBackupCodes: false,
      initialError: 'Cannot read totp.json',
    }) as any;

    const form = element.props.children[3];
    expect(form.type).toBe('form');
    const alertBox = form.props.children[2];
    expect(alertBox.props.role).toBe('alert');
    expect(alertBox.props.children[1].props.children).toBe('Cannot read totp.json');
  });
});

describe('resolveStartupLockState (fail-closed)', () => {
  it('locks app and surfaces backend error when loadTotpConfig rejects', async () => {
    const result = await resolveStartupLockState(
      vi.fn().mockResolvedValue(undefined),
      () => false,
      vi.fn().mockRejectedValue(new Error('totp.json is corrupted'))
    );

    expect(result).toEqual({
      locked: true,
      error: 'totp.json is corrupted',
    });
  });

  it('locks app when biometric is enabled even if totp is disabled', async () => {
    const result = await resolveStartupLockState(
      vi.fn().mockResolvedValue(undefined),
      () => true,
      vi.fn().mockResolvedValue({ enabled: false })
    );

    expect(result).toEqual({ locked: true, error: null });
  });

  it('locks app when totp is enabled', async () => {
    const result = await resolveStartupLockState(
      vi.fn().mockResolvedValue(undefined),
      () => false,
      vi.fn().mockResolvedValue({ enabled: true })
    );

    expect(result).toEqual({ locked: true, error: null });
  });

  it('leaves app unlocked when neither totp nor biometric is enabled and config reads cleanly', async () => {
    const result = await resolveStartupLockState(
      vi.fn().mockResolvedValue(undefined),
      () => false,
      vi.fn().mockResolvedValue({ enabled: false })
    );

    expect(result).toEqual({ locked: false, error: null });
  });
});
