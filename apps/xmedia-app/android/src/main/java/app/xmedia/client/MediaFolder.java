package app.xmedia.client;

import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.util.UUID;

/** Access a user-selected tree exclusively through the Android document provider. */
final class MediaFolder {
    private static final int GRANT = Intent.FLAG_GRANT_READ_URI_PERMISSION
        | Intent.FLAG_GRANT_WRITE_URI_PERMISSION;

    private static Uri root(Uri tree) {
        return DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree));
    }

    static String authorize(ContentResolver resolver, Uri tree) {
        Uri probe = null;
        try {
            if (!DocumentsContract.isTreeUri(tree)) return "请选择文件夹";
            probe = DocumentsContract.createDocument(resolver, root(tree), "application/octet-stream",
                "xmedia-test-" + UUID.randomUUID());
            if (probe == null) return "无法在此文件夹中创建文件";
            try (OutputStream stream = resolver.openOutputStream(probe, "w")) {
                if (stream == null) throw new IOException();
                stream.write(1);
            }
            if (!DocumentsContract.deleteDocument(resolver, probe)) throw new IOException();
            probe = null;
            resolver.takePersistableUriPermission(tree, GRANT);
            return "";
        } catch (Exception error) {
            return "无法取得此文件夹的读写权限，请重新选择";
        } finally {
            if (probe != null) removePartial(resolver, probe);
        }
    }

    private static void removePartial(ContentResolver resolver, Uri uri) {
        try { DocumentsContract.deleteDocument(resolver, uri); } catch (Exception ignored) { }
    }

    private static Uri directory(ContentResolver resolver, Uri parent, String name) throws IOException {
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(parent,
            DocumentsContract.getDocumentId(parent));
        try (Cursor c = resolver.query(children, new String[]{Document.COLUMN_DOCUMENT_ID,
                Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE}, null, null, null)) {
            if (c == null) throw new IOException();
            while (c.moveToNext()) {
                if (name.equals(c.getString(1))) {
                    if (!Document.MIME_TYPE_DIR.equals(c.getString(2))) throw new IOException();
                    return DocumentsContract.buildDocumentUriUsingTree(parent, c.getString(0));
                }
            }
        }
        Uri result = DocumentsContract.createDocument(resolver, parent, Document.MIME_TYPE_DIR, name);
        if (result == null) throw new IOException();
        return result;
    }

    static synchronized String write(ContentResolver resolver, Uri tree, File source, String relative) {
        Uri destination = null;
        try {
            String[] parts = relative.split("/");
            if (parts.length < 2) throw new IOException();
            Uri parent = root(tree);
            for (int i = 0; i < parts.length - 1; i++) {
                String part = parts[i];
                if (part.isEmpty() || part.equals(".") || part.equals("..")) throw new IOException();
                parent = directory(resolver, parent, part);
            }
            String name = source.getName();
            String ext = name.substring(name.lastIndexOf('.') + 1).toLowerCase(java.util.Locale.ROOT);
            String type = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext);
            destination = DocumentsContract.createDocument(resolver, parent,
                type == null ? "application/octet-stream" : type, name);
            if (destination == null) throw new IOException();
            try (FileInputStream input = new FileInputStream(source);
                 OutputStream output = resolver.openOutputStream(destination, "w")) {
                if (output == null) throw new IOException();
                byte[] buffer = new byte[128 * 1024];
                int n;
                while ((n = input.read(buffer)) != -1) output.write(buffer, 0, n);
            }
            return "";
        } catch (Exception error) {
            if (destination != null) removePartial(resolver, destination);
            return "系统目录写入失败，已保留本机副本。请检查空间或重新选择目录。";
        }
    }
}
