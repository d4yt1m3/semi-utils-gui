package com.semiutils.mobile;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.util.Base64;
import android.view.WindowInsets;
import android.webkit.*;
import androidx.webkit.WebViewAssetLoader;
import java.io.OutputStream;
import java.util.ArrayList;

public final class MainActivity extends Activity {
    private static final int PICK = 1, SAVE = 2;
    private WebView web;
    private ValueCallback<Uri[]> pending;
    private String jpeg;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        web = new WebView(this);
        setContentView(web);
        if (android.os.Build.VERSION.SDK_INT >= 35) {
            web.setOnApplyWindowInsetsListener((view, insets) -> {
                android.graphics.Insets i = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                view.setPadding(i.left, i.top, i.right, i.bottom);
                return insets;
            });
        }
        WebViewAssetLoader assets = new WebViewAssetLoader.Builder()
            .addPathHandler("/assets/", new WebViewAssetLoader.AssetsPathHandler(this)).build();
        web.getSettings().setJavaScriptEnabled(true);
        web.getSettings().setAllowFileAccess(false);
        web.setWebViewClient(new WebViewClient() {
            @Override public WebResourceResponse shouldInterceptRequest(WebView w, WebResourceRequest r) {
                return assets.shouldInterceptRequest(r.getUrl());
            }
            @Override public boolean shouldOverrideUrlLoading(WebView w, WebResourceRequest r) { return true; }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView w, ValueCallback<Uri[]> callback,
                                                        FileChooserParams params) {
                if (pending != null) pending.onReceiveValue(null);
                pending = callback;
                Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("image/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
                    .putExtra(Intent.EXTRA_MIME_TYPES, new String[]{"image/jpeg", "image/png"});
                try { startActivityForResult(picker, PICK); }
                catch (android.content.ActivityNotFoundException e) {
                    pending.onReceiveValue(null);
                    pending = null;
                }
                return true;
            }
        });
        web.addJavascriptInterface(new Object() {
            @JavascriptInterface public void save(String data) {
                runOnUiThread(() -> {
                    jpeg = data;
                    try {
                        startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT)
                            .addCategory(Intent.CATEGORY_OPENABLE).setType("image/jpeg")
                            .putExtra(Intent.EXTRA_TITLE, "Semi-" + System.currentTimeMillis() + ".jpg"), SAVE);
                    } catch (android.content.ActivityNotFoundException e) {
                        jpeg = null;
                        finishSave("无法打开保存窗口");
                    }
                });
            }
        }, "SemiNative");
        web.loadUrl("https://appassets.androidplatform.net/assets/index.html");
    }

    private void finishSave(String text) {
        runOnUiThread(() -> {
            if (!isDestroyed()) web.evaluateJavascript("window.exportResult('" + text + "')", null);
        });
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == PICK && pending != null) {
            ArrayList<Uri> photos = new ArrayList<>();
            if (result == RESULT_OK && data != null) {
                if (data.getClipData() != null) {
                    for (int n = 0; n < data.getClipData().getItemCount(); n++) {
                        photos.add(data.getClipData().getItemAt(n).getUri());
                    }
                } else if (data.getData() != null) photos.add(data.getData());
            }
            pending.onReceiveValue(photos.isEmpty() ? null : photos.toArray(new Uri[0]));
            pending = null;
        } else if (request == SAVE && jpeg != null) {
            String bytes = jpeg;
            jpeg = null;
            if (result != RESULT_OK || data == null || data.getData() == null) {
                finishSave("已取消保存");
                return;
            }
            Uri destination = data.getData();
            new Thread(() -> {
                try (OutputStream out = getContentResolver().openOutputStream(destination, "wt")) {
                    if (out == null) throw new java.io.IOException();
                    out.write(Base64.decode(bytes, Base64.DEFAULT));
                } catch (Exception e) { finishSave("保存失败"); return; }
                finishSave("已保存");
            }).start();
        }
    }
}
