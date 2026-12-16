import { webview } from '@kit.ArkWeb';
import { fileIo as fs, picker } from '@kit.CoreFileKit';
import { util } from '@kit.ArkTS';
import { common } from '@kit.AbilityKit';

class ExportBridge {
  private controller: webview.WebviewController;
  private context: common.UIAbilityContext;

  constructor(controller: webview.WebviewController, context: common.UIAbilityContext) {
    this.controller = controller;
    this.context = context;
  }

  save(payload: string): void {
    this.writeImage(payload);
  }

  private async writeImage(payload: string): Promise<void> {
    let status = '已取消保存';
    try {
      const options = new picker.DocumentSaveOptions();
      options.newFileNames = ['Semi-' + Date.now() + '.jpg'];
      const destinations = await new picker.DocumentViewPicker(this.context).save(options);
      if (destinations.length > 0) {
        const bytes = new util.Base64Helper().decodeSync(payload);
        const file = await fs.open(destinations[0], fs.OpenMode.WRITE_ONLY | fs.OpenMode.TRUNC);
        try {
          let offset = 0;
          while (offset < bytes.length) {
            const count = await fs.write(file.fd, bytes.buffer.slice(offset));
            if (count <= 0) {
              throw new Error('Incomplete write');
            }
            offset += count;
          }
          status = '已保存';
        } finally {
          await fs.close(file);
        }
      }
    } catch {
      status = '保存失败';
    }
    this.controller.runJavaScript("window.exportResult('" + status + "')");
  }
}

@Entry
@Component
struct Index {
  private controller: webview.WebviewController = new webview.WebviewController();
  private bridge: ExportBridge = new ExportBridge(this.controller, getContext(this) as common.UIAbilityContext);

  build() {
    Column() {
      Web({ src: $rawfile('index.html'), controller: this.controller })
        .javaScriptAccess(true)
        .javaScriptProxy({ object: this.bridge, name: 'SemiNative', methodList: ['save'], controller: this.controller })
        .width('100%')
        .height('100%')
    }
    .width('100%')
    .height('100%')
  }
}
