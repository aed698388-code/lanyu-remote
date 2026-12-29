import 'package:flutter_test/flutter_test.dart';
import 'package:lan_remote_client/protocol/messages.dart';

void main() {
  test('pairing uri roundtrip', () {
    final uri = PairingUri(host: '192.168.0.12', port: 17890, pin: '482913');
    expect(uri.toUri(), 'lanremote://192.168.0.12:17890/?pin=482913');
    final parsed = PairingUri.parse(uri.toUri());
    expect(parsed.host, '192.168.0.12');
    expect(parsed.port, 17890);
    expect(parsed.pin, '482913');
  });

  test('compact pairing payload', () {
    final parsed = PairingUri.parse('10.0.0.8:19000/654321');
    expect(parsed.host, '10.0.0.8');
    expect(parsed.port, 19000);
    expect(parsed.pin, '654321');
  });

  test('input serialization uses protocol field names', () {
    final move = InputEvent.mouseMove(1.4, -0.2);
    expect(move['t'], 'mouse_move');
    expect(move['x'], 1.0);
    expect(move['y'], 0.0);
    final key = InputEvent.key('KeyC', true, ctrl: true);
    expect(key['t'], 'key');
    expect((key['mods'] as Map)['ctrl'], true);
    expect(InputEvent.wheel(0, -120)['dy'], -120);
  });

  test('hello and ice signaling payloads', () {
    final hello = SignalMessage.hello(
      pin: '482913',
      clientId: 'c1',
      clientName: 'Pixel',
      platform: 'android',
    );
    expect(hello['type'], 'hello');
    expect(hello['protocol'], 1);
    final ice = SignalMessage.ice(candidate: 'cand', sdpMid: '0', sdpMLineIndex: 0);
    expect(ice['sdpMid'], '0');
    expect(ice['sdpMLineIndex'], 0);
  });
}
