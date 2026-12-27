import { readFile } from 'node:fs/promises';
import { expect, test } from '@playwright/test';

test('simulates the default mission and plays it back', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');

  // The wasm simulator runs in a worker; its summary arrives with an outcome.
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await expect(page.getByTestId('clock')).toHaveText('T-00:00:10');
  await expect(page.locator('canvas')).toBeVisible();

  await page.getByRole('button', { name: 'Play' }).click();
  await expect(page.getByTestId('clock')).not.toHaveText('T-00:00:10', { timeout: 15_000 });

  await page.getByRole('button', { name: 'Pause' }).click();

  await page.getByRole('tab', { name: 'Events' }).click();
  await page.getByRole('button', { name: /Payload deployment/ }).click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+01:03:\d\d/);
  await expect(page.getByLabel('Telemetry').getByText('Coasting')).toBeVisible();
  expect(errors).toEqual([]);
});

test('reruns a mission edited in the form', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Events' }).click();
  await expect(
    page.getByRole('button', { name: /Main engine cutoff .*SpaceX T\+2:\d\d · ([\d.]+ s (late|early)|on time)$/ }),
  ).toBeVisible();
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('Against SpaceX’s timeline')).toBeVisible();

  // Flown without its landing, the mission is no longer the one SpaceX published.
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Recovery').selectOption('expend');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('Booster landing')).toHaveCount(0, { timeout: 60_000 });
  await expect(page.getByText('Second-stage cutoff')).toBeVisible();
  await expect(page.getByText('Against SpaceX’s timeline')).toHaveCount(0);
});

test('flies Atlas V with its strap-ons and expends the booster', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('amazon-leo-la-07');
  await expect(page.getByLabel('Recovery')).toBeDisabled();
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  const separation = page.getByRole('button', { name: /Strap-on separation/ });
  await expect(separation).toBeVisible({ timeout: 60_000 });
  await separation.click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+00:01:4\d/);
  await expect(page.getByRole('button', { name: /Booster landing/ })).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('flies Ariane 64 to a transfer orbit, circularizes at H0+1:11 and deorbits the stage', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('amazon-leo-le-01');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  const circularization = page.getByRole('button', { name: /Vinci 2nd burn\b(?! cutoff)/ });
  await expect(circularization).toBeVisible({ timeout: 60_000 });
  await circularization.click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+01:1[01]:\d\d/);
  await expect(page.getByRole('button', { name: /Strap-on separation/ })).toContainText('4 × P120C');
  await expect(page.getByRole('button', { name: /Ariane 64 re-entry/ })).toBeVisible();
  expect(errors).toEqual([]);
});

test('sends Peregrine toward the Moon on Vulcan', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('vulcan-cert-1');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  const injection = page.getByRole('button', { name: /MES-2 cutoff/ });
  await expect(injection).toBeVisible({ timeout: 60_000 });
  await expect(injection).toContainText('C3 -2.01');
  await page.getByRole('button', { name: /Payload deployment/ }).click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+00:50:\d\d/);
  expect(errors).toEqual([]);
});

test('lands New Glenn on Jacklyn and sends ESCAPADE out', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('ng-2');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  // The default mission's deployment is listed until NG-2's results replace it.
  const deployment = page.getByRole('button', { name: /Payload deployment/ });
  await expect(deployment).toContainText('C3 -0.20', { timeout: 60_000 });
  await page.getByRole('button', { name: /Booster landing/ }).click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+00:09:\d\d/);
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('Jacklyn')).toBeVisible();
  expect(errors).toEqual([]);
});

test('turns NG-3 onto BlueBird 7’s plane and lands on one engine', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('ng-3');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  // Wait for NG-3's own SES-2: the default mission lists one too until it's replaced.
  const ses2 = page.getByRole('button', { name: /SES-2 cutoff/ });
  await expect(ses2).toContainText('49.40°', { timeout: 60_000 });
  await expect(page.getByRole('button', { name: /Landing burn on 1 engine/ })).toBeVisible();
  await page.getByRole('button', { name: /Booster landing/ }).click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+00:09:\d\d/);
  expect(errors).toEqual([]);
});

test('flies Starship Flight 15: Super Heavy offshore, the ship home to the tower’s arms', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('starship-flight-15');
  await expect(page.getByLabel('Return')).toHaveValue('recover');
  await expect(page.getByLabel('Return').locator('option:checked')).toHaveText('Catch at OLP-2 tower');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  await expect(page.getByRole('button', { name: /Booster splashdown/ })).toBeVisible({ timeout: 90_000 });
  await expect(page.getByRole('button', { name: /Landing burn on 1 engine/ }).last()).toBeVisible();
  await page.getByRole('button', { name: /Starship tower catch/ }).click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+22:3\d:\d\d/);
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByRole('heading', { name: 'Starship catch' })).toBeVisible();
  await expect(page.getByText('Caught', { exact: true })).toBeVisible();
  await expect(page.getByText('Splashed down', { exact: true })).toBeVisible();
  // The ship comes home through the next evening's air.
  await expect(page.getByText('14 Nov 2026 23:01 UTC', { exact: true })).toBeVisible();
  await expect(page.getByText('Against SpaceX’s timeline')).toBeVisible();
  expect(errors).toEqual([]);
});

test('flies HTV-X1 on H3 into the station’s plane against JAXA’s timeline', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('htv-x1');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  const seco = page.getByRole('button', {
    name: /Second-stage cutoff .*JAXA T\+13:46 · ([\d.]+ s (late|early)|on time)$/,
  });
  await expect(seco).toContainText('51.65°', { timeout: 60_000 });
  await expect(page.getByRole('button', { name: /Strap-on separation/ })).toContainText('4 × SRB-3');
  await page.getByRole('button', { name: /Payload deployment/ }).click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+00:14:\d\d/);
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('Against JAXA’s timeline')).toBeVisible();

  // An hour later the station's plane is far from the pad: the edited flight takes the plane
  // through it instead of a dogleg it couldn't fly.
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel(/^Time/).fill('2025-10-26T01:00');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('Against JAXA’s timeline')).toHaveCount(0, { timeout: 60_000 });
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await expect(page.getByText('200 × 300 km, 51.65°').first()).toBeVisible();
  expect(errors).toEqual([]);
});

test('flies ALOS-4 on H3 over its first-stage drop zone against JAXA’s timeline', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('alos-4');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  const seco = page.getByRole('button', {
    name: /Second-stage cutoff .*JAXA T\+16:13 · ([\d.]+ s (late|early)|on time)$/,
  });
  await expect(seco).toContainText('607 × 609 km', { timeout: 60_000 });
  await expect(page.getByRole('button', { name: /Strap-on separation/ })).toContainText('2 × SRB-3');
  await expect(page.getByRole('button', { name: /Deorbit burn cutoff .*JAXA T\+1:46:33/ })).toBeVisible();
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('Against JAXA’s timeline')).toBeVisible();

  // Another launch time loses the range's azimuth and drop zone with the plane, without a warning.
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel(/^Time/).fill('2024-07-01T13:06');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('Against JAXA’s timeline')).toHaveCount(0, { timeout: 60_000 });
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await expect(page.getByText(/drop point/)).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('flies Electron and its kick stage to BlackSky’s orbit against Rocket Lab’s timeline', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('electron-f60');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  const seco = page.getByRole('button', {
    name: /Second-stage cutoff .*Rocket Lab T\+9:11 · ([\d.]+ s (late|early)|on time)$/,
  });
  await expect(seco).toContainText('175 × 474 km', { timeout: 60_000 });
  await expect(page.getByRole('button', { name: /Battery hot-swap .*Rocket Lab T\+6:34/ })).toContainText('20 kg');
  await expect(page.getByRole('button', { name: /Curie burn cutoff .*Rocket Lab T\+54:43/ })).toContainText('466 ×');
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('Against Rocket Lab’s timeline')).toBeVisible();
  expect(errors).toEqual([]);
});

test('takes SXM-11 to a transfer orbit and brings the stage down from apogee', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('sxm-11');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  // Wait for SXM-11's own SES-2: the default mission lists one too until it's replaced.
  const ses2 = page.getByRole('button', { name: /SES-2 cutoff/ });
  await expect(ses2).toContainText('26.88°', { timeout: 60_000 });
  await page.getByRole('button', { name: /Disposal burn\b(?! cutoff)/ }).click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+03:59:\d\d/);
  await expect(page.getByRole('button', { name: /Falcon 9 re-entry/ })).toBeVisible();
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText(/× 24,6\d\d km, 26\.88°/)).toBeVisible();
  expect(errors).toEqual([]);
});

test('boosts NG-24’s booster back to LZ-40', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('cygnus-ng-24');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  // The default mission flies no boostback, so this is NG-24's.
  await expect(page.getByRole('button', { name: /Boostback shutdown/ })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('button', { name: /Booster landing/ }).click();
  await expect(page.getByTestId('clock')).toHaveText(/T\+00:07:4\d/);
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('LZ-40')).toBeVisible();
  await expect(page.getByText('Landed', { exact: true })).toBeVisible();
  expect(errors).toEqual([]);
});

test('flies Falcon Heavy to Roman’s escape orbit and lands both side boosters', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('roman');
  await expect(page.getByLabel('Side boosters')).toHaveValue('return');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  await expect(page.getByRole('button', { name: /Side booster separation/ })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('LZ-2', { exact: true })).toBeVisible();
  await expect(page.getByText('LZ-40', { exact: true })).toBeVisible();
  await expect(page.getByText('Landed', { exact: true })).toHaveCount(2);
  await expect(page.getByText('-0.66 km²/s²', { exact: true })).toBeVisible();
  expect(errors).toEqual([]);
});

test('flies Crew Dragon uncovered on top and won’t put a satellite there', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Preset').selectOption('crew-12');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  await expect(page.getByRole('button', { name: /Payload deployment/ })).toContainText('Crew Dragon', {
    timeout: 60_000,
  });
  await expect(page.getByRole('button', { name: /Fairing separation/ })).toHaveCount(0);
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('LZ-40')).toBeVisible();
  await expect(page.getByText('Landed', { exact: true })).toBeVisible();

  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Payload').selectOption('starlink-v2-mini');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await expect(
    page.getByText('Falcon 9 (Crew Dragon) has no payload fairing to carry Starlink V2 Mini in'),
  ).toBeVisible({
    timeout: 60_000,
  });
  expect(errors).toEqual([]);
});

test('flies in the launch-day sounding or the standard atmosphere', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await expect(page.getByText('Wind at max-Q')).toBeVisible();
  await page.getByRole('tab', { name: 'Mission' }).click();
  await expect(page.getByLabel('Atmosphere')).toHaveValue('sounding');
  await page.getByLabel('Atmosphere').selectOption('standard');
  await page.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText('US Standard 1976')).toBeVisible({ timeout: 60_000 });
  await expect(page.getByText('Wind at max-Q')).toHaveCount(0);

  // A sounding belongs to its own launch site.
  await page.getByRole('tab', { name: 'Mission' }).click();
  await page.getByLabel('Atmosphere').selectOption('sounding');
  await page.getByLabel('Site').selectOption('slc-4e');
  await expect(page.getByLabel('Atmosphere')).toBeDisabled();
  await expect(page.getByLabel('Atmosphere')).toHaveValue('standard');
});

test('builds a vehicle in the Design tab, keeps it and flies it', async ({ page }) => {
  // Two flights of the default mission and one of the design.
  test.setTimeout(150_000);
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Design' }).click();
  const design = page.getByRole('tabpanel', { name: 'Design' });
  const paper = design.getByLabel('On paper');
  await expect(paper).toContainText('Falcon 9 second stage');

  await design.getByLabel('Vehicle').fill('Falcon 9 with solids');
  await design.getByLabel('Booster', { exact: true }).selectOption({ label: 'GEM 63XL' });
  await design.getByLabel('Count').fill('4');
  await expect(paper).toContainText('Falcon 9 first stage with 4 × GEM 63XL');
  await design.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  await expect(page.getByRole('button', { name: /Strap-on separation/ })).toContainText('4 × GEM 63XL', {
    timeout: 60_000,
  });

  // The design outlasts the visit, among the vehicles to fly.
  await page.reload();
  await page.getByRole('tab', { name: 'Mission' }).click();
  const mission = page.getByRole('tabpanel', { name: 'Mission' });
  await mission.getByLabel('Vehicle').selectOption({ label: 'Falcon 9 with solids' });
  await page.getByRole('tab', { name: 'Design' }).click();
  await expect(design.getByLabel('Booster', { exact: true })).toHaveValue('2');
  await design.getByRole('button', { name: 'Delete vehicle' }).click();
  await page.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(design.getByLabel('Vehicle')).toHaveValue('Falcon 9');
  await page.getByRole('tab', { name: 'Mission' }).click();
  await expect(mission.getByRole('option', { name: 'Falcon 9 with solids' })).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('stacks a third stage in the Design tab and flies it', async ({ page }) => {
  test.setTimeout(150_000);
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Design' }).click();
  const design = page.getByRole('tabpanel', { name: 'Design' });
  const paper = design.getByLabel('On paper');

  // A copy of the upper stage to begin with, cut to 30 t of propellant: a whole second copy
  // leaves the stack too heavy to make orbit.
  await design.getByRole('button', { name: 'Add stage' }).click();
  const middle = design.getByRole('group', { name: 'Second stage' });
  await middle.getByLabel('Propellant').fill('30');
  await expect(paper).toContainText('Stage 2');
  await design.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Events' }).click();
  await expect(page.getByRole('button', { name: /Third-stage ignition/ })).toBeVisible({ timeout: 60_000 });
  await expect(page.getByRole('button', { name: /Second-stage cutoff/ })).toBeVisible();

  await page.getByRole('tab', { name: 'Design' }).click();
  await design.getByRole('button', { name: 'Remove second stage' }).click();
  await expect(paper).not.toContainText('Stage 2');
  expect(errors).toEqual([]);
});

test('keeps a stack too heavy to rise on the pad', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Design' }).click();
  const design = page.getByRole('tabpanel', { name: 'Design' });
  await design.getByLabel('Propellant').first().fill('900');
  await expect(design.getByLabel('On paper')).toContainText('Too heavy to leave the pad.');
  await design.getByRole('button', { name: 'Simulate' }).click();
  await page.getByRole('tab', { name: 'Summary' }).click();
  await expect(page.getByText(/^Liftoff thrust \(7604 kN\) is less than the vehicle's weight/)).toBeVisible({
    timeout: 60_000,
  });
  await page.getByRole('tab', { name: 'Events' }).click();
  await page.getByRole('button', { name: /Pad abort/ }).click();
  await expect(page.getByLabel('Telemetry').getByText('On the pad')).toBeVisible();
  expect(errors).toEqual([]);
});

test('exports a mission to a file and flies it back in', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/');
  await expect(page.getByText('Success', { exact: true })).toBeVisible({ timeout: 60_000 });
  await page.getByRole('tab', { name: 'Mission' }).click();
  const mission = page.getByRole('tabpanel', { name: 'Mission' });
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    mission.getByRole('button', { name: 'Export' }).click(),
  ]);
  expect(download.suggestedFilename()).toBe('starlink-10-50.json');
  const exported: unknown = JSON.parse(await readFile(await download.path(), 'utf8'));
  if (typeof exported !== 'object' || exported === null) throw new Error('Not a mission');
  const file = {
    ...exported,
    name: 'Starlink 10-50, heavier upper stage',
  };
  const text = JSON.stringify(file).replace('"propellant":107500', '"propellant":110000');
  expect(text).toContain('"propellant":110000');

  await mission.getByLabel('Mission file').setInputFiles({
    name: 'heavier.json',
    mimeType: 'application/json',
    buffer: Buffer.from(text),
  });
  await expect(page.getByText('Starlink 10-50, heavier upper stage')).toBeVisible({ timeout: 60_000 });
  await expect(mission.getByLabel('Vehicle')).toHaveValue(/^custom-/);
  await expect(mission.getByRole('option', { name: 'Falcon 9 (modified)' })).toHaveCount(1);

  await mission.getByLabel('Mission file').setInputFiles({
    name: 'notes.json',
    mimeType: 'application/json',
    buffer: Buffer.from('not a mission'),
  });
  await expect(mission.getByText('The file isn’t JSON')).toBeVisible();
  expect(errors).toEqual([]);
});
