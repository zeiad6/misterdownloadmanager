# The browser on Android

MDM for Android has its own web browser: tap **Browser** in the bottom bar. Pages open in tabs,
what they download goes straight to MDM's downloads, and ads and trackers are blocked from the
start.

## Browsing

- Type an address or a search in the bar at the top and press **Go**. Searches go to
  Google to begin with, and a new tab opens Google's page; choose another search engine in the
  browser's **Settings**.
- **Back**, **Forward**, **Reload** (or **Stop** while a page loads), the **tabs** and the
  **menu** are at the bottom, where your thumb is. The system's Back gesture closes what is open
  over the page first, then goes back a page, then leaves the browser.
- The lock before the address says the page came over a secure connection; an open lock, that it
  didn't. A site whose certificate isn't valid isn't shown. Tap the lock for the connection's
  details: whether it is secure, and the site's certificate (who it was issued to and by, its
  dates, its SHA-256 fingerprint), the connection's protocol, and the whole certificate chain;
  for a certificate that isn't valid, what is wrong with it.
- The menu: **New tab**, **New private tab**, **Home**, **Share**, **Find in page**,
  **Desktop site** (asks the site for its computer version), **Open in another app**,
  **Copy address**, **Add to MDM** (the page's address in **Add link**), **History**,
  **Downloads** (back to MDM's list) and **Settings**.
- Press and hold a link or a picture to open it in a new or a private tab, copy or share its
  address, or download it with MDM.
- A page can't send you into another app by itself: links to apps (and a site's "open in the app"
  pages, such as TikTok's) only go when you tap them; otherwise you stay on the page, or go to
  the link's own web page when it has one. A site's "open in the app" page that a redirect just
  took you to, and that has no web page to offer, sends you back to the page you were on.
- MDM can be your phone's browser: in Android's **Settings → Apps → Default apps → Browser app**,
  choose Mister Download Manager, and links you tap in other apps open in it.

## Tabs and private tabs

The tabs button shows how many tabs are open; tap it for the tab switcher, as a grid of pages or
a list (the button at the top switches). **Private** shows the private tabs. A private tab keeps
nothing in the history, and on phones whose WebView supports it (most phones with an up-to-date
Android System WebView) its cookies and site data are its own, forgotten when the last private
tab closes. Downloads from a private tab aren't kept in MDM's list once they finish (as with a
desktop browser's private window).

Tabs you aren't looking at keep their place: after a while they let their page go to save
memory, and load it again when you come back to them.

## Sharing a link to MDM

When another app shares a link with MDM, a sheet asks what to do with it before the app starts:
**Add to Downloads** hands the shared text to MDM's **Add link** (so every link in it can be
chosen, as before), and **Open in MDM Browser** opens an `http` or `https` address in this
browser. The sheet names the site the browser action will open, dims an action the shared text
can't do (no link to download, or no web address to open), and says so when neither can be had.
It shows the shared text in up to three lines and closes on **Cancel** or a tap outside it.

Only `http` and `https` addresses with a host reach the browser; other schemes (`file:`,
`content:`, `javascript:`) never do. The sheet reads the shared text once (the text extra, or
for `ACTION_VIEW` the data) and passes only the text or the checked address on to MDM's own
screen with an explicit intent. When that text is blank, the sheet falls back to the first
ClipData item's text or URI.

For **Add to Downloads**, the sharing app's subject and title (the subject preferred) and its
validated MIME type are passed on to MDM's **Add link**: the title is only a fallback when the
page states no title of its own, the MIME type is validated (`token/token`, lowercased, at
most 100 characters) and never defaulted (no type is set when the sharing app supplied none);
blank or implausible values are ignored, nothing is invented, and no stream or other extra
travels on. MDM never downloads automatically; you confirm in Add link.

## A link's preview in Add link

While you type or paste a web address in **Add link**, the sheet reads the page's own head for a
preview card. The page states its title (`og:title`, `twitter:title`, `<title>`), description
(`og:description`, `description`, `twitter:description`), site name (`og:site_name`,
`application-name`), canonical URL, Open Graph/Twitter preview image and favicon, plus the
answer's MIME essence, `Content-Length` size and a sanitized `Content-Disposition` file name
(for file-like answers). The card shows the thumbnail (when decoded), the favicon beside the
header (when decoded), the site name, the domain, the kind and a meta line
`host · kind · MIME` (HTML pages, for example, show `example.com · Web page · text/html`; a
file-like answer shows its kind and MIME instead), the canonical URL when it differs from the
address, the title (the page title, else the shared subject/title fallback) and the description.
Actions on the card: **Open in browser**, **Copy link**, **Share link** and **Reload**, plus
**Start download** on the card only for file-like previews (the sheet's bottom **Start
download** remains for every address). It reads only tags, never runs the page's scripts: a
page that states nothing, can't be reached or is too big shows **Preview unavailable** with
**Try again** instead of made-up words, and a failed read shows "Preview couldn't be loaded"
with **Try again** (a brief `HTTP <code>` detail only when controlled).

The page is read with MDM's own engine, at most 256 KiB and 8 seconds, following up to six
redirects one hop at a time. Every address it asks must be on the public internet: loopback,
private, link-local and local names never are, and a redirect that leads to one is refused. A
file-like answer is described from its headers only, its body is never downloaded, and an
HTML page's byte length is not shown as a file size. The pictures (the thumbnail and the
favicon) are fetched with the same public-internet and redirect guards but without the
page's headers, cookies, Referer or session; they are raster images only (SVG refused), at
most 2 MiB and 8 seconds each, at most 4 redirect hops, and are decoded to at most 480 px on
the longest side (tiny favicons are not upscaled); they are never uploaded anywhere. A page
read is kept for ten minutes (at most 16 kept at once) and shown again without asking;
**Reload** forgets it and asks the page again. Changing the address drops an answer that was still on the way, so a slower
page can't replace the one now in the box.

## Downloads and videos

When a page starts a download, MDM shows its file name and size; tap **Download** and it goes to
MDM's downloads with the page's cookies, so files behind a sign-in download too, under their real
name, and keep going in the background. **Show** in the message that follows opens MDM's list.

When a page plays a video, a **Video found** button appears over it: tap it for MDM's
**Download video** window, to choose its quality.

The Google Play version of MDM doesn't download from YouTube: on YouTube its browser shows no
video button and offers no download.

## Ad and tracker blocking

Blocking is on from the start. The shield beside the address shows how many ads and trackers
were blocked on the page. Tap it to see the counts, or to turn blocking off for that site (MDM
remembers it, and the shield is struck out there). To turn blocking off everywhere, open the
browser's **Settings** and switch off **Block ads and trackers**.

MDM blocks with the EasyList and EasyPrivacy lists (easylist.to), downloaded the first time the
browser opens and brought up to date every four days; **Update block lists** in Settings does it
now. The blocker is Brave's adblock-rust. It also hides the empty boxes ads leave in a page.

## Settings

Open them from the browser's menu, or from MDM's **Settings → Browser**:

- **Block ads and trackers**, and **Update block lists**;
- **Search engine**: Google, DuckDuckGo, Startpage, Brave Search, Mojeek, Qwant, Ecosia or Bing;
- **Home page**: the search engine's page, or an address of your own;
- **Clear history**, and **Clear cookies and site data** (signs you out of sites).

The browser sends no usage statistics, refuses third-party cookies and gives pages no access to
your location, camera or microphone.
