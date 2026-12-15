import { abilityAccessCtrl, common } from '@kit.AbilityKit';
import { webview, WebNetErrorList } from '@kit.ArkWeb';
import { deviceInfo } from '@kit.BasicServicesKit';
import relay from 'librelay.so';
import { labelScript } from './dashboard';
import { edgeScript } from './edges';

const ORIGIN: string = 'https://tauri.localhost';
const HOME: string = ORIGIN + '/';

@Entry
@Component
struct Index {
  private controller: webview.WebviewController = new webview.WebviewController();
  private navigation: number = 0;
  private asking: boolean = false;
  private timer: number = -1;
  private edgeTimer: number = -1;
  @State private edge: string = '#f4f6fc';
  @State private initial: boolean = true;
  @State private error: string = '';

  private async paintEdge(color: string): Promise<void> {
    const rgb = parseInt(color.slice(1), 16);
    const luma = (rgb >> 16) * 299 + ((rgb >> 8) & 255) * 587 + (rgb & 255) * 114;
    const icons = luma < 145000 ? '#FFFFFF' : '#101524';
    this.edge = color;
    try {
      const context = this.getUIContext().getHostContext() as common.UIAbilityContext;
      const win = context.windowStage.getMainWindowSync();
      win.setWindowBackgroundColor(color);
      await win.setWindowSystemBarProperties({
        statusBarColor: color, navigationBarColor: color,
        statusBarContentColor: icons, navigationBarContentColor: icons
      });
    } catch {
      // A disappearing window can no longer accept system bar updates.
    }
  }

  private async matchEdge(): Promise<void> {
    const page = this.navigation;
    try {
      if (this.initial || this.error || !relay.classify(this.controller.getUrl())) return;
      const result = await this.controller.runJavaScript(edgeScript);
      if (page !== this.navigation || !/^"?#[0-9a-f]{6}"?$/i.test(result)) return;
      const color = result.replace(/"/g, '');
      if (color !== this.edge) await this.paintEdge(color);
    } catch {
      // Navigation can detach the document while the style query is in flight.
    }
  }

  private afterRender(): void {
    clearTimeout(this.edgeTimer);
    this.edgeTimer = setTimeout(() => { this.matchEdge(); }, 350);
  }

  aboutToAppear(): void {
    this.paintEdge(this.edge);
  }

  onPageShow(): void {
    if (!this.initial) this.afterRender();
  }

  private isDashboard(): boolean {
    try {
      return !this.error && relay.classify(this.controller.getUrl()) === 1;
    } catch {
      return false;
    }
  }

  private async camera(request: PermissionRequest): Promise<void> {
    const video = ProtectedResourceType.VIDEO_CAPTURE;
    const resources = request.getAccessibleResource();
    const origin = request.getOrigin();
    if (this.asking || (origin !== ORIGIN && origin !== HOME) || !this.isDashboard() ||
      resources.length !== 1 || resources[0] !== video) {
      request.deny();
      return;
    }
    const page = this.navigation;
    this.asking = true;
    try {
      const context = this.getUIContext().getHostContext() as common.UIAbilityContext;
      const permission = await abilityAccessCtrl.createAtManager().requestPermissionsFromUser(
        context, ['ohos.permission.CAMERA']);
      if (permission.authResults[0] === 0 && page === this.navigation && this.isDashboard()) {
        request.grant([video]);
        return;
      }
    } catch {
      // On denial the shared dashboard offers the manual pairing code.
    } finally {
      this.asking = false;
    }
    request.deny();
  }

  private waitForFirstPage(): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      if (this.initial) this.fail('连接超时，请检查手机网络。');
    }, 15000);
  }

  private ready(): void {
    clearTimeout(this.timer);
    this.initial = false;
    this.matchEdge();
    this.afterRender();
  }

  private fail(reason: string): void {
    clearTimeout(this.timer);
    if (!this.error) {
      this.navigation++;
      this.error = reason;
      this.paintEdge('#f4f6fc');
    }
  }

  private retry(): void {
    // Always create a fresh GET of the dashboard. Never replay a ticket or POST.
    this.controller = new webview.WebviewController();
    this.initial = true;
    this.error = '';
  }

  onBackPress(): boolean {
    if (this.error || this.initial) return false;
    try {
      if (this.isDashboard()) return false;
      if (!this.controller.accessBackward()) {
        this.controller.loadUrl(HOME + 'index.html');
        return true;
      }
      this.controller.backward();
      return true;
    } catch {
      return false;
    }
  }

  aboutToDisappear(): void {
    clearTimeout(this.edgeTimer);
    clearTimeout(this.timer);
    this.navigation++;
  }

  build() {
    Stack() {
      // Only the backdrop goes behind system UI. Keep Web's viewport, keyboard
      // avoidance and hit targets inside ArkUI's normal safe area.
      Row().width('100%').height('100%').backgroundColor(this.edge)
        .expandSafeArea([SafeAreaType.SYSTEM, SafeAreaType.CUTOUT], [SafeAreaEdge.TOP, SafeAreaEdge.BOTTOM])
        .hitTestBehavior(HitTestMode.None)
      if (!this.error) {
        Web({ src: HOME, controller: this.controller })
          .width('100%').height('100%')
          .javaScriptAccess(true)
          .domStorageAccess(true)
          .fileAccess(false)
          .geolocationAccess(false)
          .mixedMode(MixedMode.None)
          .multiWindowAccess(false)
          .allowWindowOpenMethod(false)
          .mediaPlayGestureAccess(false)
          .keyboardAvoidMode(WebKeyboardAvoidMode.RESIZE_CONTENT)
          .javaScriptOnDocumentStart([{
            script: labelScript(ORIGIN, deviceInfo.marketName || deviceInfo.productModel),
            scriptRules: [ORIGIN]
          }])
          .onInterceptRequest((event) => {
            // Only packaged files are allowed to execute at the trusted local origin.
            const url = event.request.getRequestUrl();
            if (!url.startsWith(HOME)) return null;
            const path = url.slice(HOME.length) || 'index.html';
            const result = new WebResourceResponse();
            result.setResponseEncoding('utf-8');
            result.setResponseCode(200);
            result.setReasonMessage('OK');
            result.setResponseMimeType(path.endsWith('.js') ? 'application/javascript' :
              (path.endsWith('.css') ? 'text/css' : 'text/html'));
            switch (path) {
              // Same-origin subrequest only. A remote document cannot send this
              // header without a successful CORS preflight (never granted).
              case 'pin': {
                const header = event.request.getRequestHeader().find((h: Header) => h.headerKey.toLowerCase() === 'x-relay-gateway');
                const ok = !event.request.isMainFrame() && this.isDashboard() && header && relay.pin(header.headerValue) === 1;
                result.setResponseMimeType('text/plain');
                result.setResponseData(ok ? 'ok' : 'denied');
                break;
              }
              case 'index.html': result.setResponseData($rawfile('dashboard/index.html')); break;
              case 'app.js': result.setResponseData($rawfile('dashboard/app.js')); break;
              case 'keys.js': result.setResponseData($rawfile('dashboard/keys.js')); break;
              case 'gateway.js': result.setResponseData($rawfile('dashboard/gateway.js')); break;
              case 'jsqr/jsQR.js': result.setResponseData($rawfile('dashboard/jsqr/jsQR.js')); break;
              case 'theme.css': result.setResponseData($rawfile('dashboard/theme.css')); break;
              case 'board.css': result.setResponseData($rawfile('dashboard/board.css')); break;
              default: result.setResponseCode(404); result.setResponseData(''); break;
            }
            return result;
          })
          .onLoadIntercept((event) => {
            const r = event.data;
            return r.isMainFrame() && relay.classify(r.getRequestUrl()) === 0;
          })
          .onOverrideUrlLoading((r) => r.isMainFrame() && relay.classify(r.getRequestUrl()) === 0)
          .onControllerAttached(() => {
            this.waitForFirstPage();
          })
          .onPageBegin(() => { this.navigation++; })
          .onPageVisible(() => this.ready())
          .onPageEnd(() => this.ready())
          .onRefreshAccessedHistory(() => this.afterRender())
          .onPermissionRequest((event) => { this.camera(event.request); })
          .onSslErrorEvent((event) => {
            event.handler.handleCancel();
            if (event.isMainFrame) this.fail('证书验证失败，请检查手机时间和网络。');
          })
          .onErrorReceive((event) => {
            if (event.request.isMainFrame() && event.error.getErrorCode() !== WebNetErrorList.ERR_ABORTED) {
              this.fail('无法连接，请检查网络后再试。');
            }
          })
          .onHttpErrorReceive((event) => {
            // DSH uses 401 to serve its own first-pairing document.
            if (event.request.isMainFrame() && event.response.getResponseCode() >= 500) {
              this.fail('服务暂时不可用，请确认电脑和中继在线。');
            }
          })
          .onRenderExited(() => this.fail('页面已关闭，请重新连接。'))
      }
      if (this.initial || this.error.length > 0) {
        Column({ space: 16 }) {
          Image($r('app.media.icon')).width(68).height(68)
          Text('DSH Relay').fontSize(25).fontWeight(FontWeight.Bold).fontColor('#101C39')
          if (this.error) {
            Text(this.error).fontSize(15).fontColor('#566580').textAlign(TextAlign.Center)
            Button('返回设备看板').height(48).width(196).backgroundColor('#294FE0')
              .onClick(() => this.retry())
          } else {
            LoadingProgress().width(24).height(24).color('#294FE0')
          }
        }
        .justifyContent(FlexAlign.Center).width('100%').height('100%')
        .padding(28).backgroundColor($r('app.color.launch'))
      }
    }.width('100%').height('100%')
  }
}
