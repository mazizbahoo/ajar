---
title: Dictation
description: Speak instead of typing, with a model that runs on your PC.
---

1. Turn it on under **Settings → Dictation**.
2. Under **Model**, click **Download**.
3. Under **Commands**, record a shortcut.

Press the shortcut, speak, and press it again or [[Enter]]. The text goes where you were typing. [[Esc]] throws the
recording away. With **Hold to talk** you speak while you hold the shortcut, which can also be a single key such as the right
[[Alt]].

## Models

| Engine | Model | Languages |
| --- | --- | --- |
| Parakeet | Redux, small and fast | 10 European ones |
| Parakeet | Ultra, more accurate | 25 European ones |
| Qwen | 0.6B, slower | 30, with Chinese, Japanese and Korean |

Settings shows the size of each before you download it. The larger Qwen model of the original isn't published in a form that
Windows can run.

The model runs in a program of its own, `ajar-dictation.exe`, which ends a minute after you last used it. **Release model
from memory** changes that.

## Output

**When finished** pastes, copies or does both. **Adapt capitalization** fits the first letter to the text before the caret.
**Insert while recording** pastes piece by piece as you speak.

While Dictation is on, [AI Chat](/docs/ai) has a microphone button.

## Privacy

Sound stays in memory. It is neither saved nor sent anywhere. The only thing that goes online is the download of a model,
from GitHub, when you ask for one.
