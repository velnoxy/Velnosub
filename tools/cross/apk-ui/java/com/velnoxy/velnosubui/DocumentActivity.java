package com.velnoxy.velnosubui;

import android.app.NativeActivity;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.window.OnBackInvokedDispatcher;
import android.webkit.MimeTypeMap;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

public final class DocumentActivity extends NativeActivity {
    private static final int OPEN_DOCUMENT = 7301;
    private static final int SAVE_DOCUMENT = 7302;

    static {
        System.loadLibrary("velnosub-abi");
        System.loadLibrary("velnosub_ui");
    }

    private static native void documentResult(int status, byte[] path);
    private static native void requestClose();
    private static native void insetsChanged(int left, int top, int right, int bottom);
    private static native void textInput(int codePoint);
    private static native void textEdit(int start, int end, int selectionStart, int selectionEnd, int sequence);

    // NativeActivity only receives key events, and characters missing from the virtual key map
    // (ş, ı, ğ, ö, ü, emoji) are dropped. This view gives the keyboard a real text connection.
    private static final class TextTarget extends android.view.View {
        // Copy of the focused text field. Without the text and cursor position the keyboard
        // cannot slide the cursor, delete whole words or correct what was typed.
        final android.text.Editable text = android.text.Editable.Factory.getInstance().newEditable("");
        int field;
        int sequence;

        TextTarget(android.content.Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
            setDefaultFocusHighlightEnabled(false);
        }

        @Override public boolean onCheckIsTextEditor() {
            return true;
        }

        // NativeActivity asks for the keyboard on behalf of its own private view.
        @Override public boolean checkInputConnectionProxy(android.view.View view) {
            return true;
        }

        @Override public android.view.inputmethod.InputConnection onCreateInputConnection(
                android.view.inputmethod.EditorInfo info) {
            info.inputType = android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_FLAG_MULTI_LINE
                    | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
            info.initialSelStart = Math.max(0, android.text.Selection.getSelectionStart(text));
            info.initialSelEnd = Math.max(0, android.text.Selection.getSelectionEnd(text));
            info.imeOptions = android.view.inputmethod.EditorInfo.IME_FLAG_NO_FULLSCREEN
                    | android.view.inputmethod.EditorInfo.IME_FLAG_NO_EXTRACT_UI;
            return new TextConnection(this);
        }

        private android.view.inputmethod.InputMethodManager keyboard() {
            return getContext().getSystemService(android.view.inputmethod.InputMethodManager.class);
        }

        void reportSelection() {
            keyboard().updateSelection(this, android.text.Selection.getSelectionStart(text),
                    android.text.Selection.getSelectionEnd(text),
                    android.view.inputmethod.BaseInputConnection.getComposingSpanStart(text),
                    android.view.inputmethod.BaseInputConnection.getComposingSpanEnd(text));
        }

        // State of the Rust side; older than an edit still on its way there means outdated.
        void update(String value, int start, int end, int newField, int applied) {
            if (applied != sequence)
                return;
            boolean restart = newField != field;
            field = newField;
            if (!value.contentEquals(text)) {
                android.view.inputmethod.BaseInputConnection.removeComposingSpans(text);
                text.replace(0, text.length(), value);
                restart = true;
            }
            int from = value.offsetByCodePoints(0, start), to = value.offsetByCodePoints(0, end);
            boolean moved = from != android.text.Selection.getSelectionStart(text)
                    || to != android.text.Selection.getSelectionEnd(text);
            if (moved)
                android.text.Selection.setSelection(text, from, to);
            if (restart)
                keyboard().restartInput(this);
            else if (moved)
                reportSelection();
        }
    }
    private static native void appearanceChanged(int dark, int lightAccent, int darkAccent, int lightSurface, int darkSurface);

    private void publishAppearance() {
        int night = getResources().getConfiguration().uiMode & android.content.res.Configuration.UI_MODE_NIGHT_MASK;
        int dark = night == android.content.res.Configuration.UI_MODE_NIGHT_YES ? 1 : 0;
        if (Build.VERSION.SDK_INT >= 31) {
            appearanceChanged(dark, getColor(android.R.color.system_accent1_700),
                    getColor(android.R.color.system_accent1_200), getColor(android.R.color.system_neutral1_50),
                    getColor(android.R.color.system_neutral1_900));
        } else {
            appearanceChanged(dark, 0, 0, 0, 0);
        }
    }

    @Override protected void onResume() {
        super.onResume();
        publishAppearance();
    }

    @Override public void onConfigurationChanged(android.content.res.Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        publishAppearance();
    }

    private static void report(int status, String path) {
        documentResult(status, path.getBytes(StandardCharsets.UTF_8));
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        deleteOldImports();
        // The focused text view must not open the keyboard before a field is tapped.
        getWindow().setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_HIDDEN);
        TextTarget target = new TextTarget(this);
        addContentView(target, new android.view.ViewGroup.LayoutParams(1, 1));
        target.requestFocus();
        textTarget = target;
        getWindow().getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets area = insets.getInsets(android.view.WindowInsets.Type.systemBars()
                        | android.view.WindowInsets.Type.displayCutout() | android.view.WindowInsets.Type.ime());
                insetsChanged(area.left, area.top, area.right, area.bottom);
            } else {
                insetsChanged(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                        insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            }
            return view.onApplyWindowInsets(insets);
        });
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, DocumentActivity::requestClose);
        }
    }

    @Override public void onBackPressed() {
        requestClose();
    }

    // NativeActivity.onDestroy waits for the Rust event loop to end, but winit ignores
    // the destroy event, so the main thread would hang and the app could never reopen.
    @Override protected void onDestroy() {
        android.os.Process.killProcess(android.os.Process.myPid());
        super.onDestroy();
    }

    // Picked files are copied into the cache; copies from earlier runs are unreachable.
    private void deleteOldImports() {
        File[] old = getCacheDir().listFiles((dir, name) ->
                name.startsWith("velnosub-import-") || name.startsWith("velnosub-export-"));
        if (old == null)
            return;
        new Thread(() -> {
            for (File folder : old) {
                File[] files = folder.listFiles();
                if (files != null)
                    for (File file : files)
                        file.delete();
                folder.delete();
            }
        }, "velnosub-cache").start();
    }

    public void closeEditor() {
        runOnUiThread(this::finish);
    }

    // Named on purpose: d8 crashes on anonymous classes compiled by recent JDKs.
    private static final class TextConnection extends android.view.inputmethod.BaseInputConnection {
        private final TextTarget target;

        TextConnection(TextTarget view) {
            super(view, true);
            target = view;
        }

        @Override public android.text.Editable getEditable() {
            return target.text;
        }

        // Runs the keyboard's edit on the copy, then sends the difference to the Rust side.
        private boolean edit(java.util.function.BooleanSupplier change) {
            android.text.Editable text = target.text;
            String before = text.toString();
            int oldStart = android.text.Selection.getSelectionStart(text), oldEnd = android.text.Selection.getSelectionEnd(text);
            boolean result = change.getAsBoolean();
            String after = text.toString();
            if (target.field == 0) {
                // Unknown field: only finished text can be typed at its cursor.
                if (after.isEmpty() || getComposingSpanStart(text) >= 0)
                    return result;
                after.codePoints().forEach(DocumentActivity::textInput);
                textEdit(-1, -1, 0, 0, ++target.sequence);
                text.clear();
                return result;
            }
            int start = android.text.Selection.getSelectionStart(text), end = android.text.Selection.getSelectionEnd(text);
            if (before.equals(after) && start == oldStart && end == oldEnd)
                return result;
            int head = 0, tail = 0, shorter = Math.min(before.length(), after.length());
            while (head < shorter && before.charAt(head) == after.charAt(head))
                head++;
            if (head > 0 && Character.isHighSurrogate(before.charAt(head - 1)))
                head--;
            while (tail < shorter - head
                    && before.charAt(before.length() - 1 - tail) == after.charAt(after.length() - 1 - tail))
                tail++;
            if (tail > 0 && Character.isLowSurrogate(before.charAt(before.length() - tail)))
                tail--;
            after.substring(head, after.length() - tail).codePoints().forEach(DocumentActivity::textInput);
            textEdit(before.codePointCount(0, head), before.codePointCount(0, before.length() - tail),
                    after.codePointCount(0, Math.max(0, Math.min(start, end))),
                    after.codePointCount(0, Math.max(0, Math.max(start, end))), ++target.sequence);
            target.reportSelection();
            return result;
        }

        @Override public boolean commitText(CharSequence value, int position) {
            return edit(() -> super.commitText(value, position));
        }

        @Override public boolean setComposingText(CharSequence value, int position) {
            return edit(() -> super.setComposingText(value, position));
        }

        @Override public boolean finishComposingText() {
            return edit(super::finishComposingText);
        }

        @Override public boolean setSelection(int start, int end) {
            return edit(() -> super.setSelection(start, end));
        }

        @Override public boolean deleteSurroundingText(int before, int after) {
            return edit(() -> super.deleteSurroundingText(before, after));
        }

        @Override public boolean deleteSurroundingTextInCodePoints(int before, int after) {
            return edit(() -> super.deleteSurroundingTextInCodePoints(before, after));
        }

        // Kept in order with the edits above; other keys take the normal path.
        @Override public boolean sendKeyEvent(android.view.KeyEvent event) {
            if (target.field == 0 || event.getKeyCode() != android.view.KeyEvent.KEYCODE_DEL)
                return super.sendKeyEvent(event);
            if (event.getAction() != android.view.KeyEvent.ACTION_DOWN)
                return true;
            int start = android.text.Selection.getSelectionStart(target.text);
            int end = android.text.Selection.getSelectionEnd(target.text);
            if (start == end)
                return deleteSurroundingTextInCodePoints(1, 0);
            return edit(() -> {
                target.text.delete(Math.min(start, end), Math.max(start, end));
                return true;
            });
        }
    }

    private TextTarget textTarget;

    // Called from the Rust side when the focused text field or its cursor changes.
    public void textState(String value, int start, int end, int field, int applied) {
        runOnUiThread(() -> {
            if (textTarget != null)
                textTarget.update(value, start, end, field, applied);
        });
    }

    private String exportPath;

    // Local copy -> the document it came from or was saved to, so Save can overwrite it.
    private final java.util.Map<String, Uri> documents = new java.util.concurrent.ConcurrentHashMap<>();

    private void writeDocument(String source, Uri uri) throws IOException {
        try (OutputStream output = getContentResolver().openOutputStream(uri, "wt")) {
            if (output == null)
                throw new IOException("Missing output stream");
            Files.copy(new File(source).toPath(), output);
        }
        documents.put(source, uri);
    }

    // The title of an overwrite request is the local copy whose document should be replaced.
    private void overwriteDocument(byte[] path, byte[] title) {
        String source = new String(path, StandardCharsets.UTF_8);
        String copy = new String(title, StandardCharsets.UTF_8);
        Uri uri = documents.get(copy);
        new Thread(() -> {
            try {
                if (uri == null)
                    throw new IOException("Unknown document");
                writeDocument(source, uri);
                documents.remove(copy);
                report(1, "");
            } catch (IOException | RuntimeException error) {
                // Read-only, moved or deleted: ask where to save instead of losing the changes.
                pickDocument(3, path, new File(source).getName().getBytes(StandardCharsets.UTF_8));
            }
        }, "velnosub-document").start();
    }

    public void pickDocument(int kind, byte[] path, byte[] title) {
        if (kind == 4) {
            overwriteDocument(path, title);
            return;
        }
        runOnUiThread(() -> {
            boolean save = kind == 3;
            Intent intent = new Intent(save ? Intent.ACTION_CREATE_DOCUMENT : Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            if (save) {
                exportPath = new String(path, StandardCharsets.UTF_8);
                String name = new String(title, StandardCharsets.UTF_8);
                intent.setType(typeForExport(name));
                intent.putExtra(Intent.EXTRA_TITLE, name);
            } else {
                intent.setType(kind == 1 ? "video/*" : kind == 2 ? "audio/*" : "*/*");
            }
            try {
                startActivityForResult(intent, save ? SAVE_DOCUMENT : OPEN_DOCUMENT);
            } catch (RuntimeException error) {
                report(-1, "");
            }
        });
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != OPEN_DOCUMENT && request != SAVE_DOCUMENT)
            return;
        Uri uri = data == null ? null : data.getData();
        if (result != RESULT_OK || uri == null) {
            report(2, "");
            return;
        }
        String source = exportPath;
        new Thread(() -> {
            File file = null;
            try {
                if (request == SAVE_DOCUMENT) {
                    if (source == null)
                        throw new IOException("Missing export source");
                    writeDocument(source, uri);
                    report(1, "");
                } else {
                    file = new File(Files.createTempDirectory(getCacheDir().toPath(), "velnosub-import-").toFile(), displayName(uri));
                    try (InputStream input = getContentResolver().openInputStream(uri);
                         OutputStream output = Files.newOutputStream(file.toPath())) {
                        if (input == null)
                            throw new IOException("Missing input stream");
                        byte[] buffer = new byte[64 * 1024];
                        int count;
                        while ((count = input.read(buffer)) != -1)
                            output.write(buffer, 0, count);
                    }
                    documents.put(file.getAbsolutePath(), uri);
                    report(1, file.getAbsolutePath());
                }
            } catch (IOException | RuntimeException error) {
                if (file != null) {
                    file.delete();
                    file.getParentFile().delete();
                }
                String detail = error instanceof SecurityException
                        ? "Dosya erişim izni reddedildi."
                        : error.getLocalizedMessage();
                report(-1, detail == null ? "" : detail);
            }
        }, "velnosub-document").start();
    }

    private static String typeForExport(String name) {
        int dot = name.lastIndexOf('.');
        String extension = dot < 0 ? "" : name.substring(dot + 1).toLowerCase(Locale.ROOT);
        String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension);
        return type == null ? "application/octet-stream" : type;
    }

    private String displayName(Uri uri) {
        try (android.database.Cursor cursor = getContentResolver().query(
                uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                String name = cursor.getString(0);
                if (name != null) {
                    name = name.replace('/', '_').replace((char) 92, '_').replaceAll("[\\p{Cntrl}]", "_");
                    // Older exports could have the provider's collision number after the extension.
                    name = name.replaceFirst("(?i)^(.+)\\.(ass|ssa|srt) (\\(\\d+\\))$", "$1 $3.$2");
                    if (!name.isEmpty() && !name.equals(".") && !name.equals("..") &&
                            name.getBytes(StandardCharsets.UTF_8).length <= 240)
                        return name;
                    int dot = name.lastIndexOf('.');
                    String suffix = dot < 0 ? "" : name.substring(dot).toLowerCase(Locale.ROOT);
                    if (suffix.matches("\\.[a-z0-9]{1,8}"))
                        return "belge" + suffix;
                }
            }
        }
        return "belge.bin";
    }
}
