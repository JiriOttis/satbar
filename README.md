# Satbar

**Bitcoin on your Windows 11 taskbar.** Satbar shows the BTC/USD price, direction and percentage change just left of the notification area. Click the price for a chart. No account, API key or installer required.

[**Download for Windows x64**](https://github.com/JiriOttis/satbar/releases/latest) · [User guide](docs/guide.md) · [Release notes](CHANGELOG.md) · [Build from source](CONTRIBUTING.md#build)

![Satbar showing a 24-hour decline in dark mode and a seven-day gain in light mode, with the corresponding taskbar tickers](docs/images/preview.png)

*The same example price can be down today and up this week. Both previews use simulated data.*

## Install

1. Open the [latest release](https://github.com/JiriOttis/satbar/releases/latest). Under **Assets**, download the Windows x64 ZIP and `SHA256SUMS.txt`.
2. [Verify the ZIP](docs/guide.md#verify-a-download), then choose **Extract All** in File Explorer.
3. Run **Satbar.exe**. Look for the monochrome **₿** next to the notification area on your primary display.

The initial Windows x64 build is unsigned. Satbar runs from the extracted folder and leaves Windows startup settings alone.

## Use it

| Action | Result |
| --- | --- |
| Click the price | See cents, a chart, the high and low, and the last update time. |
| Select a period below the chart | Compare **15m · 1h · 4h · 24h · 7d · 30d · 90d · 1y**. The arrows on your keyboard work too. |
| Right-click → **Change period** | Change the taskbar percentage without opening the chart. |
| Right-click → **Also show in window** | Mirror the ticker in the bottom-right corner of a selected window while it is active. |
| Press **Esc** or click away | Close the chart. |
| Right-click → **Exit Satbar** | Quit the app. |

Satbar remembers your period. The default is **24h**. The period label stays in the chart and menu to keep the taskbar uncluttered.

## How it works

Satbar is a native Rust app. A transparent window follows the primary taskbar without installing an Explorer extension. If there is little room, the ticker switches to two lines or moves above the bar. Custom taskbars may report different positions.

Satbar requests [Bitstamp BTC/USD data](https://www.bitstamp.net/api/) directly from your PC about every 15 seconds. The chart loads separately. A **Stale** marker warns you when the last price could be out of date. See [data, privacy and limitations](docs/guide.md#prices-and-periods) for details.

## Project

[Report a bug or suggest a feature](https://github.com/JiriOttis/satbar/issues/new/choose) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Release process](docs/releasing.md)

Satbar is distributed under the [MIT License](LICENSE). Third-party software notices ship in the ZIP. Market data is subject to the provider’s separate terms.
