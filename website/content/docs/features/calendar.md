---
title: Calendar and meetings
description: Join your next meeting with one key, and see the day without opening a calendar.
---

Windows lets no ordinary app read your calendars, so you add them to Ajar once, under **Settings → Calendar**:

| Kind | For |
| --- | --- |
| **CalDAV account** | iCloud, Fastmail, Nextcloud and others. Can add events |
| **Subscription** | The secret iCal address of a Google or Outlook calendar. Read only |
| **Calendar file** | An `.ics` file on your PC |

iCloud and Fastmail want a password made for this app; you create it in your account there. Passwords and secret addresses
stay in the Windows Credential Manager.

> **Google Calendar:** open the calendar's settings and copy **Secret address in iCal format**. **Outlook on the web:**
> Settings → Calendar → Shared calendars → Publish a calendar, then copy the ICS link.

## Joining

![A meeting about to start, on its card above the other meetings](/shots/calendar.webp)

- **The card.** Five minutes before a meeting it appears above your favorites. [[Enter]] joins.
- **Join Next Meeting**, a command that can have a shortcut.
- **The tray icon**, if you want one: it lists your day, and its tooltip names the next meeting.
- **Auto Join Meetings**, which asks first unless you tell it not to.

Links to Zoom, Google Meet, Microsoft Teams, Webex and others are found in the event's address, place or notes. Zoom and
Teams open in their apps if you have them.

| Action on a meeting | Shortcut |
| --- | --- |
| Join Meeting | [[Enter]] |
| Copy Meeting Link | [[Ctrl Enter]] |
| Open in Calendar | [[Ctrl O]] |
| Show Details | [[Ctrl I]] |

**My Schedule** lists what is left of today and tomorrow, or of the next seven days. **Create Event** adds one to a CalDAV
calendar. **Open in Calendar** opens your calendar app, which Windows can't point at a single event.

**Camera Preview** shows you yourself before you join.

## Good to know

Calendars are read again when you open the palette, at most once a minute. Declined, canceled and all-day events are left
out. The switch, automatic joining and the preview are never turned on by a [backup](/docs/reference/backup).
