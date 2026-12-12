# Using Satbar

[Back to the README](../README.md)

## Verify a download

Download the Windows x64 ZIP and `SHA256SUMS.txt` from the same GitHub release. In PowerShell, open the folder containing both files and run the following command for version 0.1.0.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\Satbar-0.1.0-windows-x64.zip
Get-Content -LiteralPath .\SHA256SUMS.txt
```

Compare the two 64-character hashes, ignoring letter case. If they differ, discard the ZIP and download it again. A matching checksum checks file integrity. It does not identify the publisher. The initial executable has no Authenticode signature.

Use **Extract All** and open **Satbar.exe**. No administrator access, wallet connection or exchange credentials are needed.

## Prices and periods

A green ↗ indicates a gain, a red ↘ a decline, and a horizontal mark with 0.00% an unchanged price. The taskbar rounds to whole dollars. Click it to see cents and the selected period. Satbar calculates changes with unrounded values.

The percentage is `100 × (latest price − starting price) / starting price`. The dashed line on the chart marks the starting price. The chart’s vertical scale follows the plotted samples. The high and low include prices reached between samples.

| Period | Chart spacing | Starting price |
| --- | --- | --- |
| 15m, 1h, 4h | 1 minute | Open of the minute containing the rolling start |
| 24h | 15 minutes | Bitstamp’s 24-hour opening price |
| 7d | 1 hour | Open of the minute seven days ago |
| 30d | 6 hours | Open of the minute 30 days ago |
| 90d, 1y | 1 day | Open of the minute 90 or 365 days ago |

Satbar reads the [Bitstamp public ticker and OHLC endpoints](https://www.bitstamp.net/api/). Quotes normally refresh about every 15 seconds. Historical samples are cached in memory and refreshed on a separate schedule. The last point is the latest quote. The time in the panel is the local time of the last successful quote request.

Exchange prices and refresh times vary. Satbar displays BTC/USD from a single exchange. It cannot place orders or access funds. See the [provider’s market data information](https://www.bitstamp.net/api/) before using the data commercially.

## Status messages

| Display | Meaning |
| --- | --- |
| Connecting or Loading | Waiting for the first price. |
| Ellipsis beside the price | Getting history for the selected period. |
| A dash without a percentage | The selected period’s history is unavailable. Try **Refresh**. |
| Offline | No valid price has arrived. Check your internet connection. |
| Stale | A refresh failed or the previous quote is older than 45 seconds. The app keeps the last price and retries. |

## Placement and controls

The overlay follows Windows light or dark mode and display scaling. It appears on the primary display. It uses available space beside the tray and cannot reserve part of the taskbar. A crowded bar may trigger the compact layout or place the ticker above the bar.

If the price disappears, reveal the auto-hidden taskbar or leave full-screen mode. Check for the floating ticker above the notification area. If you have replaced Explorer’s taskbar, try the standard taskbar. Launching Satbar again normally opens the existing panel.

To see another copy in an app, right-click the ticker, choose **Also show in window**, then select a window. Activate that window to see the mirror. Choose **Taskbar only** to remove it. Closing the window or exiting Satbar clears the selection.

## Privacy and storage

- Satbar connects to `www.bitstamp.net` over HTTPS for prices and candles. The exchange receives ordinary request information, including your IP address and the requested time range.
- The window picker reads visible window titles locally. Satbar does not send them to the exchange or store them on disk.
- Satbar writes the period label to `%LOCALAPPDATA%\Satbar\period.txt` when you change it. If that file is missing or invalid, the default is 24h.
- There is no analytics service, account, automatic updater or startup registration.

## Update or remove

Right-click the price and choose **Exit Satbar**. Extract the verified new ZIP into a fresh folder and run the new executable. The selected period persists across Satbar versions.

To uninstall, exit Satbar and delete the extracted folder. To clear your preference too, delete only `%LOCALAPPDATA%\Satbar\period.txt`.
