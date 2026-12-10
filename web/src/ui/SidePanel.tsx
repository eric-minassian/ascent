import { ScrollArea } from '@eric-minassian/design/scroll-area';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@eric-minassian/design/tabs';
import { DesignEditor } from './DesignEditor.tsx';
import { Events } from './Events.tsx';
import { MissionEditor } from './MissionEditor.tsx';
import { Summary } from './Summary.tsx';

export function SidePanel() {
  return (
    <Tabs defaultValue="summary" className="flex min-h-0 flex-1 flex-col gap-0">
      <TabsList variant="line" className="shrink-0 px-3">
        <TabsTrigger value="summary">Summary</TabsTrigger>
        <TabsTrigger value="events">Events</TabsTrigger>
        <TabsTrigger value="mission">Mission</TabsTrigger>
        <TabsTrigger value="design">Design</TabsTrigger>
      </TabsList>
      <ScrollArea className="min-h-0 flex-1" scrollFade>
        <TabsContent value="summary" className="p-3">
          <Summary />
        </TabsContent>
        <TabsContent value="events" className="p-1.5">
          <Events />
        </TabsContent>
        <TabsContent value="mission" className="p-3">
          <MissionEditor />
        </TabsContent>
        <TabsContent value="design" className="p-3">
          <DesignEditor />
        </TabsContent>
      </ScrollArea>
    </Tabs>
  );
}
