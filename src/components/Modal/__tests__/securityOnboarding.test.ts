import { describe, it, expect, vi } from 'vitest';
import { enableBiometricWithRecoveryCodes } from '../SecurityOnboardingModal';

describe('SecurityOnboardingModal biometric-only recovery code guard', () => {
  it('does not enable biometric lock and returns error when recovery code generation throws', async () => {
    const setEnabled = vi.fn();
    const authenticate = vi.fn().mockResolvedValue(true);
    const generateCodes = vi.fn().mockRejectedValue(new Error('Disk write failed'));

    const result = await enableBiometricWithRecoveryCodes({
      bioName: 'Windows Hello',
      authenticate,
      generateCodes,
      setEnabled,
    });

    expect(result.ok).toBe(false);
    expect(result.error).toBe('Disk write failed');
    expect(setEnabled).not.toHaveBeenCalledWith(true);
    expect(setEnabled).toHaveBeenCalledWith(false);
  });

  it('does not enable biometric lock when recovery code generation returns empty list', async () => {
    const setEnabled = vi.fn();
    const result = await enableBiometricWithRecoveryCodes({
      bioName: 'Windows Hello',
      authenticate: vi.fn().mockResolvedValue(true),
      generateCodes: vi.fn().mockResolvedValue([]),
      setEnabled,
    });

    expect(result.ok).toBe(false);
    expect(result.error).toContain('Biometric lock was not enabled');
    expect(setEnabled).not.toHaveBeenCalledWith(true);
    expect(setEnabled).toHaveBeenCalledWith(false);
  });

  it('enables biometric lock only after recovery codes are generated successfully', async () => {
    const callOrder: string[] = [];
    const setEnabled = vi.fn((val: boolean) => {
      callOrder.push(`setEnabled:${val}`);
    });
    const generateCodes = vi.fn(async () => {
      callOrder.push('generateCodes');
      return ['AAAA-1111', 'BBBB-2222'];
    });

    const result = await enableBiometricWithRecoveryCodes({
      bioName: 'Windows Hello',
      authenticate: vi.fn().mockResolvedValue(true),
      generateCodes,
      setEnabled,
    });

    expect(result).toEqual({ ok: true, codes: ['AAAA-1111', 'BBBB-2222'] });
    expect(callOrder).toEqual(['generateCodes', 'setEnabled:true']);
  });
});
