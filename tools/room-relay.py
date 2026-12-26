"""Optional TCP rendezvous for PhiStudio. Run behind a connection-limiting firewall."""
import argparse
import asyncio

waiting = {}
endpoints = {}
active = set()


async def pump(reader, writer):
    while data := await asyncio.wait_for(reader.read(65536), 180):
        writer.write(data)
        await asyncio.wait_for(writer.drain(), 30)


async def handle(reader, writer):
    if len(active) >= 256:
        writer.close()
        return
    active.add(writer)
    handed_off = False
    try:
        header = await asyncio.wait_for(reader.readexactly(33), 5)
        tag = header[1:]
        if header[:1] == b'H':
            if tag in waiting:
                return
            peer = asyncio.get_running_loop().create_future()
            waiting[tag] = peer
            endpoints[peer] = (reader, writer)
            try:
                writer.write(b'R')
                await asyncio.wait_for(peer, 30)
                handed_off = True
            finally:
                if waiting.get(tag) is peer:
                    del waiting[tag]
                endpoints.pop(peer, None)
            return
        if header[:1] != b'G':
            return
        host = waiting.pop(tag, None)
        if not host or host.done():
            return
        host.set_result(None)
        # Host handler hands ownership of both endpoints to this task.
        other_reader, other_writer = endpoints.pop(host)
        try:
            writer.write(b'P')
            other_writer.write(b'P')
            tasks = [asyncio.create_task(pump(reader, other_writer)),
                     asyncio.create_task(pump(other_reader, writer))]
            await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
            for task in tasks:
                task.cancel()
            await asyncio.gather(*tasks, return_exceptions=True)
        finally:
            other_writer.close()
    except (TimeoutError, EOFError, OSError):
        pass
    finally:
        active.discard(writer)
        if not handed_off:
            writer.close()


async def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bind', default='127.0.0.1')
    parser.add_argument('--port', type=int, default=7401)
    args = parser.parse_args()
    server = await asyncio.start_server(handle, args.bind, args.port)
    async with server:
        await server.serve_forever()


if __name__ == '__main__':
    asyncio.run(main())
